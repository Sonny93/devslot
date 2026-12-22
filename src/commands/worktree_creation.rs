//! How devslot creates a git worktree: its place, the lock of the creation,
//! `git worktree add` with the cleanup of an interrupted one, and the
//! registration. Shared by the `WorktreeCreate` hook and `ds worktree add`.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use thiserror::Error;

use crate::checkout::{Checkout, CheckoutError};
use crate::cli::exit_code;
use crate::cli::style::Style;
use crate::commands::ensure::{EnsureResult, PROBE_TIMEOUT, ensure_directory_within};
use crate::commands::machine::Machine;
use crate::commands::registering::{announce, refusal_text, register_checkout_within};
use crate::compose::selection::select_dev_compose;
use crate::deadline::{BudgetExhausted, Deadline};
use crate::error::ToolError;
use crate::git_worktree::{
    BaseReference, ListedWorktree, WorktreeGitError, add_on_existing_branch, add_on_new_branch,
    base_reference, branch_exists, commits_between, delete_branch_within, list_worktrees_within,
    record_branch_base, remove_interrupted_worktree,
};
use crate::global_config::{GlobalConfig, home_from_environment};
use crate::kept_worktrees;
use crate::project_config::ProjectConfig;
use crate::project_definition::{has_lost_compose, is_devslot_project};
use crate::registration::{Intent, RegistrationOutcome};
use crate::registry::record::normalize_path;
use crate::session_leases;
use crate::shell_quote::shell_quote;
use crate::worktree_lock::{LockPurpose, WorktreeKey, WorktreeLock, WorktreeLockError};

const MAX_NAME_LENGTH: usize = 100;
/// Claude Code kills the hook after 180 seconds; the work stops before that.
/// `ds worktree add` keeps the same budget, for the Bash timeout agents give it.
pub const WORKTREE_CREATE_BUDGET: Duration = Duration::from_secs(170);
/// Registration is skipped when less than this is left: the first command of
/// the agent registers the worktree anyway.
const MIN_REGISTRATION_BUDGET: Duration = Duration::from_secs(20);
/// The most the notes on a new or reused branch (the recorded base, the
/// count of commits) may take together; they are skipped when less than
/// [`MIN_REGISTRATION_BUDGET`] plus this is left.
const BRANCH_NOTE_BUDGET: Duration = Duration::from_secs(10);
/// The reason git gives the lock it holds on a worktree while creating it.
const INITIALIZING_LOCK_REASON: &str = "initializing";
/// What the wait for the lock of the worktree leaves of the budget: the copy
/// that waited then lists the worktrees and reopens it, with or without the
/// lock. The first copy can
/// hold the lock for minutes (a slow `post-checkout`), so the wait is long.
const CREATE_LOCK_MARGIN: Duration = Duration::from_secs(10);
/// How long each step of the cleanup of an interrupted creation may take.
const CLEANUP_STEP_TIMEOUT: Duration = Duration::from_secs(10);
const PLAIN_STYLE: Style = Style { color: false };
const REFUSAL_CLOSING_LINE: &str = "the worktree was created but devslot did not register it; fix the errors, then run ds up in it";

/// Why a worktree was not created.
#[derive(Debug, Error)]
pub enum CreationFailure {
    /// The worktree name is not a safe slug.
    #[error("the worktree name {name:?} is not valid: {reason}")]
    InvalidName {
        /// The name given.
        name: String,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// The folder is not inside a git repository.
    #[error("{} is not inside a git repository", .0.display())]
    NotInGit(PathBuf),
    /// Nothing tells where to put worktrees.
    #[error("cannot place the worktree: set [worktrees] root in the global config, or HOME")]
    NoWorktreesRoot,
    /// The repository folder has no usable name.
    #[error("cannot name the worktrees folder after the repository at {}", .0.display())]
    UnusableRepositoryName(PathBuf),
    /// The target folder is taken.
    #[error("{} already exists", .0.display())]
    TargetExists(PathBuf),
    /// An earlier creation of the worktree was interrupted and left it locked.
    #[error("{} was left half-created by an interrupted creation; remove it with git worktree remove --force --force {} or ds worktree rm --force {}", .0.display(), quoted(.0), quoted(.0))]
    HalfCreated(PathBuf),
    /// The worktree exists and someone locked it.
    #[error("{} is locked; run git worktree unlock {} first", .0.display(), quoted(.0))]
    Locked(PathBuf),
    /// Another creation of the worktree still holds its lock.
    #[error("another creation of {} is still running; try again once it has finished", .0.display())]
    CreationInProgress(PathBuf),
    /// The lock of the worktree cannot be keyed: its parent folder is missing.
    #[error("cannot lock the creation of {}: its parent folder cannot be resolved", .0.display())]
    NoLockKey(PathBuf),
    /// The lock file of the worktree cannot be used.
    #[error(transparent)]
    Lock(#[from] WorktreeLockError),
    /// A parent folder cannot be created.
    #[error("cannot create {}: {source}", path.display())]
    CreateDirectory {
        /// The folder.
        path: PathBuf,
        /// The underlying error.
        source: io::Error,
    },
    /// Git refused, or could not run.
    #[error(transparent)]
    Git(#[from] WorktreeGitError),
    /// The checkout cannot be examined.
    #[error(transparent)]
    Checkout(#[from] CheckoutError),
}

impl CreationFailure {
    /// 1 when git or the state of the folder refused the operation, 2 when
    /// the tool itself failed or the input is invalid.
    pub const fn exit_code(&self) -> u8 {
        match self {
            Self::Git(WorktreeGitError::Rejected { .. }) => exit_code::ERROR,
            _ => exit_code::TOOL_FAILURE,
        }
    }
}

/// Why `name` cannot be a worktree and branch name: letters, digits, `.`, `_`
/// and `-` only, not starting with `.` or `-`, no `..`, at most 100 characters.
pub fn validate_name(name: &str) -> Result<(), CreationFailure> {
    name_problem(name).map_or(Ok(()), |reason| {
        Err(CreationFailure::InvalidName {
            name: name.to_owned(),
            reason,
        })
    })
}

fn name_problem(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("it is empty");
    }
    if name.len() > MAX_NAME_LENGTH {
        return Some("it is longer than 100 characters");
    }
    if name.starts_with(['.', '-']) {
        return Some("it starts with . or -");
    }
    if name.contains("..") {
        return Some("it contains ..");
    }
    if !name.chars().all(is_name_character) {
        return Some("it holds a character other than a letter, a digit, . _ or -");
    }
    None
}

fn is_name_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
}

/// Where a worktree goes, and the repository it belongs to.
pub struct Placement {
    /// The folder of the worktree.
    pub target: PathBuf,
    /// The root of the main checkout of the repository.
    pub main_root: PathBuf,
}

/// Where the worktree called `name` of the repository holding `directory`
/// goes; its parent folder is created.
pub fn place_worktree(
    directory: &Path,
    name: &str,
    global: &GlobalConfig,
    deadline: Deadline,
) -> Result<Placement, CreationFailure> {
    let checkout = Checkout::locate_within(directory, deadline)?;
    if !checkout.is_git {
        return Err(CreationFailure::NotInGit(checkout.root));
    }
    let target = target_path(&checkout, global, name)?;
    prepare_parent(&target)?;
    Ok(Placement {
        target,
        main_root: checkout.main_root.unwrap_or(checkout.root),
    })
}

/// Creates the worktree called `name`, or reopens it, on a branch of the same
/// name: the existing one, else a new one from the main checkout.
pub fn create_worktree(
    directory: &Path,
    name: &str,
    (machine, global): (&Machine, &GlobalConfig),
    deadline: Deadline,
) -> Result<PathBuf, CreationFailure> {
    let placement = place_worktree(directory, name, global, deadline)?;
    let creation = Creation {
        target: &placement.target,
        main_root: &placement.main_root,
        name,
        state_directory: machine.paths.state_directory(),
    };
    create_within(&creation, lock_wait(deadline), deadline)
}

/// How long a creation waits for another one of the same worktree.
pub fn lock_wait(deadline: Deadline) -> Duration {
    deadline.remaining().saturating_sub(CREATE_LOCK_MARGIN)
}

/// What one creation needs, whoever holds the lock.
struct Creation<'a> {
    target: &'a Path,
    main_root: &'a Path,
    name: &'a str,
    state_directory: &'a Path,
}

/// `path` as one shell word, for a command the reader copies.
fn quoted(path: &Path) -> String {
    shell_quote(&path.display().to_string())
}

/// Creates or reopens the worktree under its lock, waiting `wait` for another
/// holder to let go.
fn create_within(
    creation: &Creation,
    wait: Duration,
    deadline: Deadline,
) -> Result<PathBuf, CreationFailure> {
    let target = creation.target;
    let key =
        WorktreeKey::of(target).ok_or_else(|| CreationFailure::NoLockKey(target.to_path_buf()))?;
    let state_directory = creation.state_directory;
    let Some(_lock) =
        WorktreeLock::acquire_within(state_directory, &key, wait, LockPurpose::Create)?
    else {
        let holder = WorktreeLock::purpose_of_holder(state_directory, &key);
        return reopen_after_lock_timeout(creation, holder, deadline);
    };
    let path = create_or_reopen(creation, &key, deadline)?;
    kept_worktrees::forget(state_directory, &key);
    Ok(path)
}

/// The lock is still held after the whole wait: when the holder is a creation
/// and it already made the worktree, reopen it without the lock (this only
/// reads); with any other holder (a removal, or one that did not say), or when
/// the worktree is not ready, say that the other operation is running and
/// print no path.
fn reopen_after_lock_timeout(
    creation: &Creation,
    holder: Option<LockPurpose>,
    deadline: Deadline,
) -> Result<PathBuf, CreationFailure> {
    let target = creation.target;
    let in_progress = || CreationFailure::CreationInProgress(target.to_path_buf());
    if holder != Some(LockPurpose::Create) || std::fs::symlink_metadata(target).is_err() {
        return Err(in_progress());
    }
    reopen_worktree(target, creation.main_root, deadline).map_err(|failure| match failure {
        CreationFailure::HalfCreated(_) | CreationFailure::Locked(_) => failure,
        _ => in_progress(),
    })
}

fn create_or_reopen(
    creation: &Creation,
    key: &WorktreeKey,
    deadline: Deadline,
) -> Result<PathBuf, CreationFailure> {
    let target = creation.target;
    if std::fs::symlink_metadata(target).is_ok() {
        return reopen_worktree(target, creation.main_root, deadline);
    }
    add_from_main_checkout(creation, deadline)?;
    session_leases::clear(creation.state_directory, key);
    canonical_path(target)
}

/// The path of a worktree that was just created, links resolved.
pub fn canonical_path(target: &Path) -> Result<PathBuf, CreationFailure> {
    target.canonicalize().map_err(|source| {
        CreationFailure::Checkout(CheckoutError::Resolve {
            path: target.to_path_buf(),
            source,
        })
    })
}

fn add_from_main_checkout(creation: &Creation, deadline: Deadline) -> Result<(), CreationFailure> {
    let Creation {
        target,
        main_root,
        name,
        ..
    } = *creation;
    let some_deadline = Some(deadline);
    let base = if branch_exists(main_root, name, some_deadline)? {
        None
    } else {
        Some(base_reference(main_root, some_deadline)?)
    };
    let start = base.as_ref().map(BaseReference::as_str);
    add_worktree(main_root, target, name, start, deadline)?;
    note_branch(main_root, name, base.as_ref(), deadline);
    Ok(())
}

/// Where the worktree called `name` of the repository of `checkout` lives:
/// `<[worktrees] root>/<repository>/<name>`.
pub fn target_path(
    checkout: &Checkout,
    global: &GlobalConfig,
    name: &str,
) -> Result<PathBuf, CreationFailure> {
    let root = global
        .worktrees_root(home_from_environment().as_deref())
        .ok_or(CreationFailure::NoWorktreesRoot)?;
    let repository = checkout.repository_name()?;
    if matches!(repository.as_str(), "" | "." | "..") {
        return Err(CreationFailure::UnusableRepositoryName(
            checkout.root.clone(),
        ));
    }
    Ok(normalize_path(&root.join(repository).join(name)))
}

/// The path of the existing worktree at `target`, refused when it is locked,
/// half-created or not a linked worktree of this repository.
pub fn reopen_worktree(
    target: &Path,
    main_root: &Path,
    deadline: Deadline,
) -> Result<PathBuf, CreationFailure> {
    if !target.is_dir() {
        return Err(CreationFailure::TargetExists(target.to_path_buf()));
    }
    let canonical = target
        .canonicalize()
        .map_err(|source| CheckoutError::Resolve {
            path: target.to_path_buf(),
            source,
        })?;
    refuse_locked(main_root, (&canonical, target), deadline)?;
    let existing = Checkout::locate_within(&canonical, deadline)?;
    let is_linked_worktree_of_repository = existing.is_git
        && existing.root == canonical
        && existing.main_root.as_deref() == Some(main_root);
    if !is_linked_worktree_of_repository {
        return Err(CreationFailure::TargetExists(target.to_path_buf()));
    }
    Ok(canonical)
}

/// Refuses a worktree git keeps locked: with the reason git writes during a
/// creation, an interrupted one; with any other, one someone locked.
fn refuse_locked(
    main_root: &Path,
    (canonical, target): (&Path, &Path),
    deadline: Deadline,
) -> Result<(), CreationFailure> {
    let timeout = deadline
        .clamp(CLEANUP_STEP_TIMEOUT)
        .ok_or(CheckoutError::Budget(BudgetExhausted))?;
    let listed = list_worktrees_within(main_root, timeout)?;
    let Some(worktree) = listed
        .iter()
        .find(|listed| listed.is_locked && listed.is_at(canonical))
    else {
        return Ok(());
    };
    if worktree.lock_reason.as_deref() == Some(INITIALIZING_LOCK_REASON) {
        return Err(CreationFailure::HalfCreated(target.to_path_buf()));
    }
    Err(CreationFailure::Locked(target.to_path_buf()))
}

fn prepare_parent(target: &Path) -> Result<(), CreationFailure> {
    let Some(parent) = target.parent() else {
        return Ok(());
    };
    std::fs::create_dir_all(parent).map_err(|source| CreationFailure::CreateDirectory {
        path: parent.to_path_buf(),
        source,
    })
}

/// `git worktree add` of the branch `name`, new from `start` when there is
/// one, else the existing branch. An interrupted creation is cleaned up,
/// unless only its `post-checkout` hook was cut short.
pub fn add_worktree(
    main_root: &Path,
    target: &Path,
    name: &str,
    start: Option<&str>,
    deadline: Deadline,
) -> Result<(), CreationFailure> {
    let timeout =
        add_timeout(deadline.remaining()).ok_or(CheckoutError::Budget(BudgetExhausted))?;
    let added = match start {
        Some(start) => add_on_new_branch(main_root, target, name, start, timeout),
        None => add_on_existing_branch(main_root, target, name, timeout),
    };
    let Err(error) = &added else {
        return Ok(());
    };
    if !error.is_interruption() {
        return Ok(added?);
    }
    match resolve_interruption(main_root, target, deadline) {
        InterruptionAction::Keep => {
            eprintln!(
                "ds: warning: the post-checkout hook of the repository did not finish in time; the worktree {} was created",
                target.display()
            );
            return Ok(());
        }
        InterruptionAction::CleanUp => {
            let created_branch = start.is_some().then_some(name);
            clean_up_interrupted(main_root, target, created_branch, deadline);
        }
        InterruptionAction::LeaveAndFail => {}
    }
    Ok(added?)
}

/// Best effort, stderr only: records the base of a new branch, or says how
/// many commits a reused branch already holds. Skipped when too little of the
/// budget is left, and bounded by [`BRANCH_NOTE_BUDGET`] when it runs.
fn note_branch(main_root: &Path, name: &str, base: Option<&BaseReference>, deadline: Deadline) {
    let Some(budget) = deadline.clamp_leaving(BRANCH_NOTE_BUDGET, MIN_REGISTRATION_BUDGET) else {
        return;
    };
    let notes = Some(Deadline::starting_now(budget));
    match base {
        Some(base) => record_base(main_root, name, base, notes),
        None => announce_reused_branch(main_root, name, notes),
    }
}

fn record_base(main_root: &Path, name: &str, base: &BaseReference, deadline: Option<Deadline>) {
    let BaseReference::Branch(branch) = base else {
        return;
    };
    if let Err(error) = record_branch_base(main_root, (name, branch), deadline) {
        eprintln!(
            "ds: warning: could not record {branch} as the base of {name}: {error}; pass --onto {branch} to ds worktree land"
        );
    }
}

fn announce_reused_branch(main_root: &Path, name: &str, deadline: Option<Deadline>) {
    let Ok(base) = base_reference(main_root, deadline) else {
        return;
    };
    let reference = format!("refs/heads/{name}");
    let Ok(count) = commits_between(main_root, (base.as_str(), &reference), deadline) else {
        return;
    };
    eprintln!(
        "ds: reusing the existing branch {name}: {count} commit(s) not in {}",
        base.as_str()
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InterruptionAction {
    Keep,
    CleanUp,
    LeaveAndFail,
}

/// Git unlocks a worktree once its checkout is done, before `post-checkout`
/// runs: a worktree that is listed and unlocked is complete. When the listing
/// failed (`Err`), nothing is known: nothing is deleted and the add fails.
fn after_interruption(listing: Result<Option<&ListedWorktree>, ()>) -> InterruptionAction {
    match listing {
        Err(()) => InterruptionAction::LeaveAndFail,
        Ok(Some(worktree)) if !worktree.is_locked => InterruptionAction::Keep,
        Ok(_) => InterruptionAction::CleanUp,
    }
}

/// What to do with the worktree after an interrupted add.
fn resolve_interruption(main_root: &Path, target: &Path, deadline: Deadline) -> InterruptionAction {
    let Some(timeout) = deadline.clamp(CLEANUP_STEP_TIMEOUT) else {
        return after_interruption(Err(()));
    };
    let Ok(listed) = list_worktrees_within(main_root, timeout) else {
        return after_interruption(Err(()));
    };
    let canonical = target.canonicalize().ok();
    let entry = canonical
        .as_deref()
        .and_then(|path| listed.iter().find(|worktree| worktree.is_at(path)));
    after_interruption(Ok(entry))
}

/// How long `git worktree add` may run: what is left of the budget minus
/// [`MIN_REGISTRATION_BUDGET`], which stays for the cleanup and the
/// registration; `None` when nothing is left.
fn add_timeout(remaining: Duration) -> Option<Duration> {
    let timeout = remaining.saturating_sub(MIN_REGISTRATION_BUDGET);
    (!timeout.is_zero()).then_some(timeout)
}

/// Best effort: removes the folder and the git record of a worktree whose
/// creation was cut short, and the branch when that creation made it. Failures
/// are noted on stderr; the caller returns the original failure.
fn clean_up_interrupted(
    main_root: &Path,
    target: &Path,
    created_branch: Option<&str>,
    deadline: Deadline,
) {
    let step_timeout = |deadline: Deadline| deadline.clamp(CLEANUP_STEP_TIMEOUT);
    let removed = step_timeout(deadline).map_or(
        Err(WorktreeGitError::from(CheckoutError::Budget(
            BudgetExhausted,
        ))),
        |timeout| remove_interrupted_worktree(main_root, target, timeout),
    );
    if let Err(error) = removed {
        eprintln!(
            "ds: warning: could not remove the half-created worktree {}: {error}",
            target.display()
        );
    }
    let Some(branch) = created_branch else {
        return;
    };
    let deleted = step_timeout(deadline)
        .map_or(Err(CheckoutError::Budget(BudgetExhausted)), |timeout| {
            delete_branch_within(main_root, branch, timeout)
        });
    if let Err(error) = deleted {
        eprintln!("ds: warning: could not delete the branch {branch}: {error}");
    }
}

/// Whether enough of the budget is left to register the worktree.
fn has_budget_to_register(remaining: Duration) -> bool {
    remaining >= MIN_REGISTRATION_BUDGET
}

/// Registers the new worktree when the budget allows; a failure is a warning.
pub fn register_worktree(
    path: &Path,
    (machine, global): (&Machine, &GlobalConfig),
    deadline: Deadline,
) {
    if !has_budget_to_register(deadline.remaining()) {
        eprintln!(
            "ds: warning: not enough time left to register {}; the first agent command will register it",
            path.display()
        );
        return;
    }
    let result = if is_registered(path, machine) {
        refresh_registered(path, deadline)
    } else {
        try_register(path, (machine, global), deadline)
    };
    if let Err(error) = result {
        eprintln!(
            "ds: warning: could not register {}: {error}; the worktree was created, run ds up in it to try again",
            path.display()
        );
    }
}

fn is_registered(path: &Path, machine: &Machine) -> bool {
    machine
        .store
        .read()
        .is_ok_and(|registry| registry.find(path).is_some())
}

fn refresh_registered(path: &Path, deadline: Deadline) -> Result<(), ToolError> {
    match ensure_directory_within(path, PLAIN_STYLE, Some(deadline))? {
        EnsureResult::Silent => {}
        EnsureResult::Done { lines, .. } | EnsureResult::Refused { lines } => {
            for line in lines {
                eprintln!("{line}");
            }
        }
    }
    Ok(())
}

fn try_register(
    path: &Path,
    (machine, global): (&Machine, &GlobalConfig),
    deadline: Deadline,
) -> Result<(), ToolError> {
    let checkout = Checkout::locate_within(path, deadline)?;
    if !global
        .auto
        .covers(&checkout.root, home_from_environment().as_deref())
    {
        return Ok(());
    }
    let config = ProjectConfig::load(&checkout.root)?;
    let selection = select_dev_compose(&checkout.root, config.compose_file.as_deref());
    if !is_devslot_project(&config, &selection) {
        return Ok(());
    }
    let registry = machine.store.read()?;
    if registry
        .find(&checkout.root)
        .is_some_and(|instance| has_lost_compose(instance, &selection))
    {
        return Ok(());
    }
    let outcome = register_checkout_within(
        &checkout,
        machine,
        global,
        Intent::Explicit,
        (PROBE_TIMEOUT, Some(deadline)),
    )?;
    match outcome {
        RegistrationOutcome::Registered(registration) => announce(&registration, PLAIN_STYLE),
        RegistrationOutcome::SkippedOptedOut => {}
        RegistrationOutcome::Refused(refusal) => {
            eprintln!("ds: warning: {} is not registered", checkout.root.display());
            eprint!(
                "{}",
                refusal_text(&refusal, machine, PLAIN_STYLE, REFUSAL_CLOSING_LINE)
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_register_when_the_remaining_budget_is_at_least_the_minimum() {
        assert!(has_budget_to_register(MIN_REGISTRATION_BUDGET));
        assert!(has_budget_to_register(WORKTREE_CREATE_BUDGET));
    }

    const SHORT_WAIT: Duration = Duration::from_millis(100);

    fn linked_worktree(name: &str) -> (tempfile::TempDir, tempfile::TempDir, PathBuf, PathBuf) {
        let repository = repository_with_commit();
        let main_root = repository.path().canonicalize().unwrap();
        let worktrees = tempfile::tempdir().unwrap();
        let target = worktrees.path().join(name);
        git(
            &main_root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                name,
                target.to_str().unwrap(),
            ],
        );
        (repository, worktrees, main_root, target)
    }

    fn create_while_held(purpose: LockPurpose) -> Result<PathBuf, CreationFailure> {
        let (_repository, _worktrees, main_root, target) = linked_worktree("feature");
        let state = tempfile::tempdir().unwrap();
        let key = WorktreeKey::of(&target).unwrap();
        let _held = WorktreeLock::try_acquire(state.path(), &key, purpose)
            .unwrap()
            .unwrap();
        let creation = Creation {
            target: &target,
            main_root: &main_root,
            name: "feature",
            state_directory: state.path(),
        };

        create_within(
            &creation,
            SHORT_WAIT,
            Deadline::starting_now(WORKTREE_CREATE_BUDGET),
        )
    }

    #[test]
    fn should_say_the_creation_is_running_when_a_removal_holds_the_lock_of_an_existing_worktree() {
        let result = create_while_held(LockPurpose::Remove);

        assert!(matches!(
            result,
            Err(CreationFailure::CreationInProgress(_))
        ));
    }

    #[test]
    fn should_reopen_the_worktree_without_the_lock_when_a_creation_holds_it() {
        let result = create_while_held(LockPurpose::Create);

        assert!(result.is_ok());
    }

    #[test]
    fn should_say_the_creation_is_running_when_the_lock_timed_out_and_nothing_exists() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("feat");
        let creation = Creation {
            target: &target,
            main_root: directory.path(),
            name: "feat",
            state_directory: directory.path(),
        };
        let deadline = Deadline::starting_now(Duration::from_secs(60));

        let result = reopen_after_lock_timeout(&creation, Some(LockPurpose::Create), deadline);

        assert!(matches!(
            result,
            Err(CreationFailure::CreationInProgress(_))
        ));
    }

    #[test]
    fn should_say_the_creation_is_running_when_the_holder_did_not_say_what_it_does() {
        let (_repository, _worktrees, main_root, target) = linked_worktree("feature");
        let creation = Creation {
            target: &target,
            main_root: &main_root,
            name: "feature",
            state_directory: &main_root,
        };
        let deadline = Deadline::starting_now(WORKTREE_CREATE_BUDGET);

        let result = reopen_after_lock_timeout(&creation, None, deadline);

        assert!(matches!(
            result,
            Err(CreationFailure::CreationInProgress(_))
        ));
    }

    #[test]
    fn should_skip_registration_when_the_remaining_budget_is_below_the_minimum() {
        let just_below = Duration::from_secs(19);

        assert!(!has_budget_to_register(just_below));
        assert!(!has_budget_to_register(Duration::ZERO));
    }

    fn git(directory: &Path, arguments: &[&str]) {
        let status = std::process::Command::new("git")
            .args(arguments)
            .current_dir(directory)
            .status()
            .unwrap();
        assert!(status.success(), "git {arguments:?}");
    }

    fn repository_with_commit() -> tempfile::TempDir {
        let directory = tempfile::tempdir().unwrap();
        git(directory.path(), &["init", "-q", "-b", "main"]);
        git(
            directory.path(),
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "first",
            ],
        );
        directory
    }

    fn branch_listed(main_root: &Path, name: &str) -> bool {
        let output = std::process::Command::new("git")
            .args(["branch", "--list", name])
            .current_dir(main_root)
            .output()
            .unwrap();
        !output.stdout.is_empty()
    }

    #[test]
    fn should_leave_the_budget_minus_the_registration_minimum_to_the_add() {
        assert_eq!(
            add_timeout(Duration::from_secs(150)),
            Some(Duration::from_secs(130))
        );
        assert_eq!(add_timeout(MIN_REGISTRATION_BUDGET), None);
        assert_eq!(add_timeout(Duration::from_secs(5)), None);
        assert_eq!(add_timeout(Duration::ZERO), None);
    }

    fn add_locked_worktree(main_root: &Path, target: &Path, reason: &str) {
        let path = target.to_str().unwrap();
        git(main_root, &["worktree", "add", "-q", "-b", "feature", path]);
        git(main_root, &["worktree", "lock", "--reason", reason, path]);
    }

    #[test]
    fn should_refuse_as_half_created_when_reopening_a_worktree_locked_while_initializing() {
        let repository = repository_with_commit();
        let main_root = repository.path().canonicalize().unwrap();
        let worktrees = tempfile::tempdir().unwrap();
        let target = worktrees.path().join("feature");
        add_locked_worktree(&main_root, &target, INITIALIZING_LOCK_REASON);
        let deadline = Deadline::starting_now(WORKTREE_CREATE_BUDGET);

        let result = reopen_worktree(&target, &main_root, deadline);

        assert!(matches!(result, Err(CreationFailure::HalfCreated(_))));
    }

    #[test]
    fn should_refuse_as_locked_when_reopening_a_worktree_locked_for_another_reason() {
        let repository = repository_with_commit();
        let main_root = repository.path().canonicalize().unwrap();
        let worktrees = tempfile::tempdir().unwrap();
        let target = worktrees.path().join("feature");
        add_locked_worktree(&main_root, &target, "on a usb drive");
        let deadline = Deadline::starting_now(WORKTREE_CREATE_BUDGET);

        let result = reopen_worktree(&target, &main_root, deadline);

        assert!(matches!(result, Err(CreationFailure::Locked(_))));
    }

    #[test]
    fn should_reopen_an_unlocked_worktree() {
        let repository = repository_with_commit();
        let main_root = repository.path().canonicalize().unwrap();
        let worktrees = tempfile::tempdir().unwrap();
        let target = worktrees.path().join("feature");
        git(
            &main_root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feature",
                target.to_str().unwrap(),
            ],
        );
        let deadline = Deadline::starting_now(WORKTREE_CREATE_BUDGET);

        let reopened = reopen_worktree(&target, &main_root, deadline).unwrap();

        assert_eq!(reopened, target.canonicalize().unwrap());
    }

    #[test]
    fn should_keep_the_worktree_when_the_add_is_cut_short_in_the_post_checkout_hook() {
        let repository = repository_with_commit();
        let main_root = repository.path().canonicalize().unwrap();
        let hook = main_root.join(".git/hooks/post-checkout");
        crate::test_executable::install_executable(&hook, "#!/bin/sh\nexec sleep 3\n");
        let worktrees = tempfile::tempdir().unwrap();
        let target = worktrees.path().join("feature");
        let deadline = Deadline::starting_now(MIN_REGISTRATION_BUDGET + Duration::from_secs(1));

        let result = add_worktree(&main_root, &target, "feature", Some("main"), deadline);

        assert!(result.is_ok());
        assert!(target.is_dir());
        assert!(branch_listed(&main_root, "feature"));
    }

    #[test]
    fn should_remove_the_worktree_and_the_new_branch_when_cleaning_up() {
        let repository = repository_with_commit();
        let main_root = repository.path().canonicalize().unwrap();
        let worktrees = tempfile::tempdir().unwrap();
        let target = worktrees.path().join("feature");
        add_locked_worktree(&main_root, &target, INITIALIZING_LOCK_REASON);
        let deadline = Deadline::starting_now(WORKTREE_CREATE_BUDGET);

        clean_up_interrupted(&main_root, &target, Some("feature"), deadline);

        assert!(!target.exists());
        assert!(!branch_listed(&main_root, "feature"));
    }

    fn listed(is_locked: bool) -> ListedWorktree {
        ListedWorktree {
            path: PathBuf::from("/wt/feature"),
            branch: None,
            is_locked,
            lock_reason: is_locked.then(|| INITIALIZING_LOCK_REASON.to_owned()),
        }
    }

    #[test]
    fn should_keep_the_worktree_when_it_is_listed_and_unlocked() {
        assert_eq!(
            after_interruption(Ok(Some(&listed(false)))),
            InterruptionAction::Keep
        );
    }

    #[test]
    fn should_leave_everything_and_fail_when_the_listing_failed() {
        assert_eq!(
            after_interruption(Err(())),
            InterruptionAction::LeaveAndFail
        );
    }

    #[test]
    fn should_clean_up_when_the_worktree_is_locked_or_not_listed() {
        assert_eq!(
            after_interruption(Ok(Some(&listed(true)))),
            InterruptionAction::CleanUp
        );
        assert_eq!(after_interruption(Ok(None)), InterruptionAction::CleanUp);
    }

    #[test]
    fn should_accept_a_slug_when_validating_the_name() {
        for name in ["feature-x", "fix_1.2", "A", "a.b-c_d", &"a".repeat(100)] {
            assert!(validate_name(name).is_ok(), "{name}");
        }
    }

    #[test]
    fn should_reject_the_name_when_it_is_unsafe() {
        let too_long = "a".repeat(101);
        for name in [
            "",
            ".hidden",
            "-flag",
            "..",
            "a..b",
            "a/b",
            "a b",
            "a\nb",
            "é",
            "a:b",
            too_long.as_str(),
        ] {
            assert!(validate_name(name).is_err(), "{name:?}");
        }
    }
}
