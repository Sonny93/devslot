//! `ds worktree land [--onto <branch>]`: fast-forwards a local branch, checked
//! out or not, onto the branch of the current linked worktree, then pushes it
//! (unless `[land] push = false`). It only ever fast-forwards: when the base
//! moved, the worktree is rebased by hand first. It never forces, stashes or
//! resets. One landing at a time per target branch. It prints a `land:` line
//! that says what was pushed and deleted on the remote.

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use thiserror::Error;

use super::land_memory::{PendingLanding, recall, remember};
use super::land_overwrite::{list_paths, untracked_blockers};
use super::land_publication::{Publication, PublishRequest, PushPlan, publish};
use super::machine::{Machine, locate_checkout};
use crate::checkout::CheckoutError;
use crate::cli::args::WorktreeLandArguments;
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::deadline::Deadline;
use crate::error::ToolError;
use crate::git_remote::commit_id;
use crate::git_worktree::{
    WorktreeGitError, base_config_key, branch_exists, commits_between, current_branch,
    fast_forward_branch, fast_forward_onto, is_ancestor, is_symbolic_reference, list_worktrees,
    operation_in_progress, read_committed_file, read_config, reference_exists, short_commit,
    worktree_status,
};
use crate::last_landing::{self, LastLanding};
use crate::paths::DevslotPaths;
use crate::project_config::{CONFIG_FILE, ProjectConfig};
use crate::worktree_lock::{LockPurpose, WorktreeKey, WorktreeLock};

const HEAD: &str = "HEAD";
const OTHER_LANDING_WAIT: Duration = Duration::from_secs(60);
/// Agents give the command 180 s: ds ends by itself before it is killed.
const LAND_BUDGET: Duration = Duration::from_secs(170);
const FAST_FORWARD_TIMEOUT: Duration = Duration::from_secs(120);
/// A merge cut short can leave a half-updated checkout: it is not started
/// with less than this.
const MINIMUM_FAST_FORWARD_TIME: Duration = Duration::from_secs(30);

/// Why nothing was landed. Each one is a refusal, exit code 1.
#[derive(Debug, Error)]
enum Refusal {
    #[error("{} is not inside a git repository", .0.display())]
    NotInGit(PathBuf),
    #[error(
        "{} is the main checkout, not a linked worktree; run ds worktree land from a linked worktree",
        .0.display()
    )]
    MainCheckout(PathBuf),
    #[error("the worktree is on a detached HEAD; check out a branch before landing")]
    DetachedWorktree,
    #[error(
        "no base is recorded for the branch {branch} (it was created before ds worktree land existed); pass --onto <branch>"
    )]
    NoTarget { branch: String },
    #[error(
        "the worktree has {count} uncommitted change(s) to tracked files; commit them first, nothing was landed"
    )]
    UncommittedChanges { count: usize },
    #[error("{0} is not a local branch; nothing was landed")]
    UnknownTarget(String),
    #[error("{0} is the branch of this worktree; pass the branch to land on")]
    OwnBranch(String),
    #[error("{0} is an alias of another branch; land on that branch, nothing was landed")]
    AliasTarget(String),
    #[error("another land onto {0} is in progress; run ds worktree land again")]
    OtherLanding(String),
    #[error(
        "{target} is checked out in {}, which is missing; restore it or run `git worktree prune`, nothing was landed",
        .path.display()
    )]
    MissingCheckout { path: PathBuf, target: String },
    #[error(
        "{checkout} has {count} uncommitted change(s) to tracked files; commit them there first, nothing was landed"
    )]
    ModifiedCheckout {
        checkout: TargetCheckout,
        count: usize,
    },
    #[error("{operation} is in progress in {checkout}; finish or abort it, nothing was landed")]
    BusyCheckout {
        checkout: TargetCheckout,
        operation: &'static str,
    },
    #[error(
        "the base moved: run `git rebase {target}` here, resolve, commit, then run ds worktree land again"
    )]
    BaseMoved { target: String },
    #[error(
        "the landing would overwrite {paths} in {checkout}, which git does not track there; move them aside or remove them from the branch, nothing was landed"
    )]
    WouldOverwrite {
        checkout: TargetCheckout,
        paths: String,
    },
    #[error(
        "too little time is left to land safely; run ds worktree land again, nothing was landed"
    )]
    OutOfTime,
    #[error(
        "git refused the fast-forward (the base may be checked out or being rebased); nothing was landed"
    )]
    GitRefused,
    #[error(
        "{0} did not receive the commit (another branch was checked out meanwhile?); check your branches, nothing was pushed"
    )]
    TargetNotMoved(String),
}

/// A checkout that has the target branch: the landing happens in its files.
#[derive(Debug, Clone)]
struct TargetCheckout {
    root: PathBuf,
    is_main: bool,
}

impl fmt::Display for TargetCheckout {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = if self.is_main {
            "the main checkout"
        } else {
            "the worktree"
        };
        write!(formatter, "{kind} {}", self.root.display())
    }
}

enum LandFailure {
    Refused(Refusal),
    Tool(ToolError),
}

impl From<Refusal> for LandFailure {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<CheckoutError> for LandFailure {
    fn from(error: CheckoutError) -> Self {
        Self::Tool(error.into())
    }
}

impl From<WorktreeGitError> for LandFailure {
    fn from(error: WorktreeGitError) -> Self {
        match error {
            WorktreeGitError::Tool(error) => error.into(),
            WorktreeGitError::Rejected { .. } => Refusal::GitRefused.into(),
        }
    }
}

struct LinkedWorktree {
    root: PathBuf,
    main_root: PathBuf,
    branch: String,
}

#[derive(Debug, PartialEq, Eq)]
enum Landing {
    NothingToLand {
        target: String,
    },
    Landed {
        target: String,
        old_commit: String,
        new_commit: String,
        commit_count: usize,
    },
}

/// What a landing did: the local fast-forward, then the publication.
struct LandReport {
    landing: Landing,
    publication: Publication,
    worktree: LinkedWorktree,
    target: String,
    previous_base: String,
}

/// Lands the branch of the worktree the current folder belongs to.
pub fn run_worktree_land(arguments: &WorktreeLandArguments) -> Result<u8, ToolError> {
    match land(arguments.onto.as_deref()) {
        Ok(report) => {
            record_last_landing_or_warn(&report);
            print_report(&report)
        }
        Err(LandFailure::Refused(refusal)) => {
            eprintln!("ds: error: {refusal}");
            Ok(exit_code::ERROR)
        }
        Err(LandFailure::Tool(error)) => Err(error),
    }
}

/// `ds ls` shows it: a landing that cannot be recorded is still a landing.
fn record_last_landing_or_warn(report: &LandReport) {
    let landing = LastLanding {
        landed_at: LastLanding::seconds_of(SystemTime::now()),
        branch: report.worktree.branch.clone(),
        target: report.target.clone(),
        base: report.publication.base_word(),
        remote_branch: report.publication.remote_branch_word(),
    };
    let outcome = DevslotPaths::from_process()
        .map_err(|error| error.to_string())
        .and_then(|paths| {
            last_landing::record(
                paths.state_directory(),
                &report.worktree.main_root,
                &landing,
            )
            .map_err(|error| error.to_string())
        });
    if let Err(error) = outcome {
        eprintln!("ds: warning: could not record this landing for ds ls: {error}");
    }
}

fn print_report(report: &LandReport) -> Result<u8, ToolError> {
    let request = PublishRequest {
        worktree_root: &report.worktree.root,
        main_root: &report.worktree.main_root,
        branch: &report.worktree.branch,
        target: &report.target,
        previous_base: &report.previous_base,
        remote_base: None,
    };
    let mut standard_error = std::io::stderr();
    let _ = write!(
        standard_error,
        "{}",
        report.publication.describe_problems(&request)
    );
    let _ = standard_error.flush();
    let text = format!(
        "{}{}{}",
        render_landing(&report.landing),
        report.publication.describe_published(&request),
        report.publication.land_line()
    );
    write_stdout(&text)?;
    Ok(report.publication.exit_code())
}

fn land(onto: Option<&str>) -> Result<LandReport, LandFailure> {
    let deadline = Deadline::starting_now(LAND_BUDGET);
    let worktree = locate_linked_worktree()?;
    let target = resolve_target(&worktree, onto)?;
    ensure_target_branch(&worktree, &target)?;
    let _lock = lock_target(&worktree.main_root, &target)?;
    ensure_committed(&worktree)?;
    let checkout = locate_target(&worktree.main_root, &target)?;
    if let Some(checkout) = &checkout {
        ensure_checkout_ready(checkout, &target)?;
    }
    let target_reference = format!("refs/heads/{target}");
    let landed_commit = commit_id(&worktree.root, HEAD)?;
    if !is_ancestor(&worktree.root, &target_reference, &landed_commit)? {
        return Err(Refusal::BaseMoved { target }.into());
    }
    if let Some(checkout) = &checkout {
        ensure_no_untracked_overwrite(&worktree, checkout, (&target_reference, &landed_commit))?;
    }
    let is_in_main = checkout.as_ref().is_some_and(|checkout| checkout.is_main);
    let plan = prepare_push_plan(&worktree, &target, is_in_main)?;
    let remembered = recall(&worktree.main_root, (&worktree.branch, &target))?;
    let first_landed = remembered
        .as_ref()
        .map_or(&landed_commit, |remembered| &remembered.commit);
    let remote_base = fetched_base(&worktree, &target, (&plan, first_landed))?.or_else(|| {
        remembered
            .as_ref()
            .and_then(|remembered| remembered.remote_base.clone())
    });
    let base = match &remembered {
        Some(remembered) => remembered.base.clone(),
        None => commit_id(&worktree.root, &target_reference)?,
    };
    let pending = PendingLanding {
        base,
        commit: landed_commit,
        target: target.clone(),
        remote_base: remote_base.clone(),
    };
    let timeout = fast_forward_timeout(deadline)?;
    remember_or_warn(&worktree, Some(&pending));
    let landing = fast_forward(
        &worktree,
        checkout.as_ref(),
        (&target, &pending.commit),
        timeout,
    )
    .inspect_err(|_| remember_or_warn(&worktree, remembered.as_ref()))?;
    let previous_base = pending.base;
    let request = PublishRequest {
        worktree_root: &worktree.root,
        main_root: &worktree.main_root,
        branch: &worktree.branch,
        target: &target,
        previous_base: &previous_base,
        remote_base: remote_base.as_deref(),
    };
    let publication = publish(&plan, &request, deadline);
    if publication.is_remote_branch_settled() {
        remember_or_warn(&worktree, None);
    }
    Ok(LandReport {
        landing,
        publication,
        worktree,
        target,
        previous_base,
    })
}

/// The remote-tracking branch of the target as it is before the push: what
/// it holds is not work of this worktree, however far behind the local base
/// is. `None` once it holds `landed_commit`: the base was pushed already.
fn fetched_base(
    worktree: &LinkedWorktree,
    target: &str,
    (plan, landed_commit): (&PushPlan, &str),
) -> Result<Option<String>, LandFailure> {
    let PushPlan::Push { remote, .. } = plan else {
        return Ok(None);
    };
    let tracking = format!("refs/remotes/{remote}/{target}");
    if !reference_exists(&worktree.root, &tracking, None)?
        || is_ancestor(&worktree.root, landed_commit, &tracking)?
    {
        return Ok(None);
    }
    Ok(Some(commit_id(&worktree.root, &tracking)?))
}

/// Losing this memory only leaves a branch on the remote: never a reason to
/// stop a landing.
fn remember_or_warn(worktree: &LinkedWorktree, landing: Option<&PendingLanding>) {
    if let Err(error) = remember(&worktree.main_root, &worktree.branch, landing) {
        eprintln!(
            "ds: warning: could not update what is remembered of this landing: {error}; the branch may stay on the remote"
        );
    }
}

/// The push policy comes from the main checkout, read before the
/// fast-forward: after it, `devslot.toml` there is the one of the branch. When
/// the target is not checked out there, its own `devslot.toml` can also
/// disable the push.
fn prepare_push_plan(
    worktree: &LinkedWorktree,
    target: &str,
    is_in_main: bool,
) -> Result<PushPlan, LandFailure> {
    let config = ProjectConfig::load(&worktree.main_root)
        .map_err(|error| LandFailure::Tool(error.into()))?;
    let is_push_enabled = config.land_push.unwrap_or(true)
        && (is_in_main || is_push_enabled_by_target(&worktree.main_root, target)?);
    PushPlan::prepare(is_push_enabled, &worktree.root, target).map_err(LandFailure::from)
}

fn is_push_enabled_by_target(main_root: &Path, target: &str) -> Result<bool, LandFailure> {
    let reference = format!("refs/heads/{target}");
    let Some(text) = read_committed_file(main_root, &reference, CONFIG_FILE)? else {
        return Ok(true);
    };
    let config =
        ProjectConfig::from_text(&text).map_err(|error| LandFailure::Tool(error.into()))?;
    Ok(config.land_push.unwrap_or(true))
}

fn ensure_no_untracked_overwrite(
    worktree: &LinkedWorktree,
    checkout: &TargetCheckout,
    (target_reference, landed_commit): (&str, &str),
) -> Result<(), LandFailure> {
    if commits_to_land(worktree, (target_reference, landed_commit))? == 0 {
        return Ok(());
    }
    let blockers = untracked_blockers(&checkout.root, (target_reference, landed_commit))?;
    if blockers.is_empty() {
        return Ok(());
    }
    Err(Refusal::WouldOverwrite {
        checkout: checkout.clone(),
        paths: list_paths(&blockers),
    }
    .into())
}

fn commits_to_land(worktree: &LinkedWorktree, range: (&str, &str)) -> Result<usize, LandFailure> {
    Ok(commits_between(&worktree.root, range, None)?)
}

fn fast_forward_timeout(deadline: Deadline) -> Result<Duration, Refusal> {
    deadline
        .clamp(FAST_FORWARD_TIMEOUT)
        .filter(|timeout| *timeout >= MINIMUM_FAST_FORWARD_TIME)
        .ok_or(Refusal::OutOfTime)
}

/// Merges in the checkout that has the target, or moves the branch alone when
/// none has it, then makes sure the target received the commit.
fn fast_forward(
    worktree: &LinkedWorktree,
    checkout: Option<&TargetCheckout>,
    (target, landed_commit): (&str, &str),
    timeout: Duration,
) -> Result<Landing, LandFailure> {
    let target_reference = format!("refs/heads/{target}");
    let commit_count = commits_to_land(worktree, (&target_reference, landed_commit))?;
    if commit_count == 0 {
        return Ok(Landing::NothingToLand {
            target: target.to_owned(),
        });
    }
    let old_commit = short_commit(&worktree.main_root, &target_reference)?;
    let outcome = match checkout {
        Some(checkout) => fast_forward_onto(&checkout.root, landed_commit, timeout),
        None => fast_forward_branch(&worktree.main_root, (&worktree.branch, target), timeout),
    };
    let has_received = is_ancestor(&worktree.main_root, landed_commit, &target_reference)?;
    confirm_fast_forward(outcome, has_received, target)?;
    let new_commit = short_commit(&worktree.main_root, &target_reference)?;
    Ok(Landing::Landed {
        target: target.to_owned(),
        old_commit,
        new_commit,
        commit_count,
    })
}

/// Git can fail or be cut short after it moved the target, in a `post-merge`
/// hook for one: the landing happened then, and goes on to be published.
fn confirm_fast_forward(
    outcome: Result<(), WorktreeGitError>,
    has_received: bool,
    target: &str,
) -> Result<(), LandFailure> {
    match (outcome, has_received) {
        (Ok(()), true) => Ok(()),
        (Ok(()), false) => Err(Refusal::TargetNotMoved(target.to_owned()).into()),
        (Err(error), false) => Err(error.into()),
        (Err(error), true) => {
            eprintln!("ds: warning: {error}, but {target} received the branch");
            Ok(())
        }
    }
}

fn locate_linked_worktree() -> Result<LinkedWorktree, LandFailure> {
    let checkout = locate_checkout().map_err(LandFailure::Tool)?;
    if !checkout.is_git {
        return Err(Refusal::NotInGit(checkout.root).into());
    }
    let Some(main_root) = checkout.main_root else {
        return Err(Refusal::MainCheckout(checkout.root).into());
    };
    let Some(branch) = current_branch(&checkout.root)? else {
        return Err(Refusal::DetachedWorktree.into());
    };
    Ok(LinkedWorktree {
        root: checkout.root,
        main_root,
        branch,
    })
}

fn resolve_target(worktree: &LinkedWorktree, onto: Option<&str>) -> Result<String, LandFailure> {
    if let Some(target) = onto {
        return Ok(target.to_owned());
    }
    let key = base_config_key(&worktree.branch);
    match read_config(&worktree.root, &key)? {
        Some(target) => Ok(target),
        None => Err(Refusal::NoTarget {
            branch: worktree.branch.clone(),
        }
        .into()),
    }
}

fn ensure_committed(worktree: &LinkedWorktree) -> Result<(), LandFailure> {
    let status = worktree_status(&worktree.root)?;
    if status.tracked_changes > 0 {
        return Err(Refusal::UncommittedChanges {
            count: status.tracked_changes,
        }
        .into());
    }
    if status.untracked_files > 0 {
        eprintln!(
            "ds: warning: {} untracked file(s) in the worktree are not landed",
            status.untracked_files
        );
    }
    Ok(())
}

/// The target has to be an existing branch of its own, so that it is safe in
/// a refspec and that no checked out branch moves under another name.
fn ensure_target_branch(worktree: &LinkedWorktree, target: &str) -> Result<(), LandFailure> {
    if !branch_exists(&worktree.main_root, target, None)? {
        return Err(Refusal::UnknownTarget(target.to_owned()).into());
    }
    if target == worktree.branch {
        return Err(Refusal::OwnBranch(target.to_owned()).into());
    }
    if is_symbolic_reference(&worktree.main_root, &format!("refs/heads/{target}"))? {
        return Err(Refusal::AliasTarget(target.to_owned()).into());
    }
    Ok(())
}

/// Held from the checks to the end of the push.
fn lock_target(main_root: &Path, target: &str) -> Result<WorktreeLock, LandFailure> {
    let machine = Machine::from_process().map_err(LandFailure::Tool)?;
    let key = WorktreeKey::of_land_target(main_root, target);
    let lock = WorktreeLock::acquire_within(
        machine.paths.state_directory(),
        &key,
        OTHER_LANDING_WAIT,
        LockPurpose::Land,
    )
    .map_err(|error| LandFailure::Tool(error.into()))?;
    lock.ok_or_else(|| Refusal::OtherLanding(target.to_owned()).into())
}

/// The checkout that has `target`; `None` when no worktree does.
fn locate_target(main_root: &Path, target: &str) -> Result<Option<TargetCheckout>, LandFailure> {
    let listed = list_worktrees(main_root)?
        .into_iter()
        .find(|listed| listed.branch.as_deref() == Some(target));
    let main_path = main_root
        .canonicalize()
        .unwrap_or_else(|_| main_root.to_path_buf());
    Ok(listed.map(|listed| {
        let is_main = listed.is_at(&main_path);
        TargetCheckout {
            root: if is_main {
                main_root.to_path_buf()
            } else {
                listed.path
            },
            is_main,
        }
    }))
}

/// The main checkout may have uncommitted changes, git keeps them; another
/// worktree belongs to somebody else and has to be clean.
fn ensure_checkout_ready(checkout: &TargetCheckout, target: &str) -> Result<(), LandFailure> {
    if !checkout.is_main {
        ensure_clean_worktree(checkout, target)?;
    }
    if let Some(operation) = operation_in_progress(&checkout.root)? {
        return Err(Refusal::BusyCheckout {
            checkout: checkout.clone(),
            operation,
        }
        .into());
    }
    Ok(())
}

fn ensure_clean_worktree(checkout: &TargetCheckout, target: &str) -> Result<(), LandFailure> {
    let is_there = checkout.root.join(".git").exists()
        && current_branch(&checkout.root)?.as_deref() == Some(target);
    if !is_there {
        return Err(Refusal::MissingCheckout {
            path: checkout.root.clone(),
            target: target.to_owned(),
        }
        .into());
    }
    let count = worktree_status(&checkout.root)?.tracked_changes;
    if count > 0 {
        return Err(Refusal::ModifiedCheckout {
            checkout: checkout.clone(),
            count,
        }
        .into());
    }
    Ok(())
}

fn render_landing(landing: &Landing) -> String {
    match landing {
        Landing::NothingToLand { target } => {
            format!("nothing to land: this branch is already at {target}\n")
        }
        Landing::Landed {
            target,
            old_commit,
            new_commit,
            commit_count,
        } => {
            let noun = if *commit_count == 1 {
                "commit"
            } else {
                "commits"
            };
            format!("{target} moved from {old_commit} to {new_commit} ({commit_count} {noun})\n")
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn landed(commit_count: usize) -> Landing {
        Landing::Landed {
            target: "main".to_owned(),
            old_commit: "abc1234".to_owned(),
            new_commit: "def5678".to_owned(),
            commit_count,
        }
    }

    #[test]
    fn should_say_how_far_the_target_moved_when_rendering_a_landing() {
        assert_eq!(
            render_landing(&landed(3)),
            "main moved from abc1234 to def5678 (3 commits)\n"
        );
    }

    #[test]
    fn should_use_the_singular_when_one_commit_landed() {
        assert_eq!(
            render_landing(&landed(1)),
            "main moved from abc1234 to def5678 (1 commit)\n"
        );
    }

    #[test]
    fn should_say_there_is_nothing_to_land_when_rendering_an_empty_landing() {
        let landing = Landing::NothingToLand {
            target: "main".to_owned(),
        };

        assert_eq!(
            render_landing(&landing),
            "nothing to land: this branch is already at main\n"
        );
    }

    #[test]
    fn should_refuse_the_fast_forward_when_too_little_time_is_left() {
        let deadline = Deadline::starting_now(Duration::from_secs(29));

        let timeout = fast_forward_timeout(deadline);

        assert!(matches!(timeout, Err(Refusal::OutOfTime)), "{timeout:?}");
    }

    #[test]
    fn should_keep_the_usual_timeout_when_the_budget_is_barely_used() {
        let deadline = Deadline::starting_now(LAND_BUDGET);

        let timeout = fast_forward_timeout(deadline);

        assert_eq!(timeout.ok(), Some(FAST_FORWARD_TIMEOUT));
    }
}
