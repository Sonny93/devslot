//! Removing a linked worktree, for `ds hook worktree-remove` and
//! `ds worktree rm`. The order keeps the worst outcomes out of reach:
//!
//! 1. checks with no side effect: the path is the root of a linked worktree
//!    that git lists at exactly that path, the registry entry is read, the
//!    worktree is not locked, no process of somebody else (another session,
//!    an editor) runs in it, no other Claude Code session holds a lease on
//!    it (see `session_leases`), and, when a session closes it, it holds no
//!    unsaved work: only `ds worktree rm` from a terminal may delete that;
//!
//!    The hook can start while the session being deleted is still exiting
//!    (Claude Code's agent view does not wait for it): once a `claude`
//!    process or another session's lease is among what refuses, it checks
//!    again for [`SESSION_EXIT_GRACE`] before giving up;
//! 2. the app of the instance (its systemd unit) and the instance's processes
//!    are stopped (only the ones that belong to it), then the check for
//!    somebody else's processes runs again, because stopping can take seconds
//!    and a person can wait at a prompt. A refusal in step 1 never stops the
//!    app;
//! 3. `git worktree remove --force`; when git fails after it forgot the
//!    worktree, the removal goes on and the leftover folder is reported;
//! 4. the app is stopped once more, because a `ds up` that ran meanwhile may
//!    have started it again, then the instance's Docker data is deleted by
//!    label and its entry forgotten: when that last stop fails the entry
//!    stays, so no app outlives its entry;
//! 5. the branch is deleted when it is merged.

use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use thiserror::Error;

use crate::app_unit::{
    SYSTEM_CGROUP_ROOT, SystemdUserManager, UnitManager, forget_fingerprint, stop_app, unit_name,
};
use crate::checkout::{Checkout, CheckoutError};
use crate::cli::exit_code;
use crate::commands::machine::Machine;
use crate::commands::registering::LOCK_TIMEOUT;
use crate::commands::shared_step::release_shared;
use crate::compose::runner::{ComposeRunner, DockerRunner, delete_project_data};
use crate::deadline::Deadline;
use crate::ensure_cache::remove_checkout_entries;
use crate::error::ToolError;
use crate::git_worktree::{
    WorktreeGitError, base_config_key, branch_exists, current_branch, delete_branch, head_commit,
    is_ancestor, is_branch_merged, list_worktrees, read_config, remove_worktree,
    uncommitted_change_count, unreachable_commit_count,
};
use crate::instance_processes::{
    CLAUDE_COMM, InstanceScope, ProcessControl, ProcessMarker, ProcessSummary, Requester,
    SystemProcesses, join_summaries,
};
use crate::kept_worktrees::{self, KeptCode};
use crate::registry::record::{InstanceRecord, RegistryChange};
use crate::session_leases::{self, SessionLease, join_descriptions};
use crate::shell_quote::shell_quote;
use crate::worktree_lock::WorktreeKey;

const DETACHED_HEAD_NAME: &str = "HEAD";
const NO_WORK_SHOWN: UnsavedWork = UnsavedWork {
    uncommitted_changes: 0,
    unreachable_commits: 0,
};
/// Claude Code kills the removal hook after 180 seconds; the checks stop before that.
const HOOK_REMOVAL_BUDGET: Duration = Duration::from_secs(150);
/// How long the hook waits for a session that is still exiting.
const SESSION_EXIT_GRACE: Duration = Duration::from_secs(10);
const APP_STOP_MINIMUM_REMAINING: Duration = Duration::from_secs(30);
const SESSION_EXIT_POLL: Duration = Duration::from_millis(250);
/// What the refusals of the hook start with. Agent view shows about the first
/// 60 characters of the message, `ds:` prefix included.
const CLOSE_SESSION_FIRST: &str = "close the other Claude session, then delete again";
const STOP_PROGRAMS_FIRST: &str = "stop the programs left here, then delete again";
const UNSAVED_WORK_FIRST: &str = "unsaved work, kept: get the command with ds ls";
const UNLOCK_FIRST: &str = "unlock it with git worktree unlock, then delete again";
const REMOVE_COMMAND: &str = "worktree remove";
/// Why a worktree is kept when another creation or removal of it is running.
pub const BUSY_REASON: &str = "another creation or removal of this worktree was running";

/// Why a worktree was not removed, or not fully.
#[derive(Debug, Error)]
pub enum RemovalFailure {
    /// The path is not the root of a linked worktree, so nothing was removed.
    #[error("{} is not the root of a linked worktree; nothing was removed", .0.display())]
    NotLinkedWorktree(PathBuf),
    /// The worktree is locked: nothing was stopped, deleted or forgotten.
    #[error(
        "{UNLOCK_FIRST}. Git locked this worktree and nothing was deleted: git worktree unlock {}",
        quoted(.0)
    )]
    Locked(PathBuf),
    /// Another session or program runs in the worktree: nothing was deleted
    /// or forgotten (instance processes may already be stopped).
    #[error("{}", describe_use_refusal(.path, .processes, &[], *.requester))]
    InUse {
        /// The worktree.
        path: PathBuf,
        /// The processes of somebody else that run in it.
        processes: Vec<ProcessSummary>,
        /// Whoever asked, which decides what the message tells them to do.
        requester: Requester,
    },
    /// Another Claude Code session holds a lease on the worktree (it ran
    /// `ds up`, `ds run` or `ds reset` there): nothing was deleted or
    /// forgotten (instance processes may already be stopped).
    #[error("{}", describe_use_refusal(.path, &[], .sessions, *.requester))]
    SessionsActive {
        /// The worktree.
        path: PathBuf,
        /// The sessions that hold it.
        sessions: Vec<SessionLease>,
        /// Whoever asked, which decides what the message tells them to do.
        requester: Requester,
    },
    /// Git refused, or could not run.
    #[error(transparent)]
    Git(#[from] WorktreeGitError),
    /// Work appeared in the worktree after it was shown: nothing was deleted
    /// or forgotten (instance processes are stopped).
    #[error("{}", describe_unsaved_work(.path, .work))]
    UnsavedWork {
        /// The worktree.
        path: PathBuf,
        /// What it holds now.
        work: UnsavedWork,
    },
    /// A closing session would delete unsaved work: nothing was stopped,
    /// deleted or forgotten (or, when the work appeared meanwhile, nothing was
    /// deleted or forgotten).
    #[error("{}", describe_unsaved_work_in_session(.path, .work))]
    UnsavedWorkInSession {
        /// The worktree.
        path: PathBuf,
        /// What it holds.
        work: UnsavedWork,
    },
    /// The checkout cannot be examined.
    #[error(transparent)]
    Checkout(#[from] CheckoutError),
    /// The worktree is not the one that was shown: it is gone or was replaced
    /// while `ds worktree rm` waited, so nothing was removed.
    #[error("the worktree {} changed since the preview; nothing was removed, run the command again", .0.display())]
    ChangedSincePreview(PathBuf),
    /// Somebody took the worktree back into use while it was being removed
    /// again: nothing was deleted or forgotten.
    #[error("{} was taken back into use; nothing was removed", .0.display())]
    RetryCancelled(PathBuf),
    /// Another creation or removal of the worktree holds its lock.
    #[error("another creation or removal of {} is running; nothing was removed, try again", .0.display())]
    Busy(PathBuf),
    /// The app of the instance could not be stopped: nothing was deleted or
    /// forgotten, since a worktree must not go while its app runs.
    #[error(
        "the app of {instance} could not be stopped ({reason}); nothing was deleted. Stop it, then delete again"
    )]
    AppNotStopped {
        /// The instance.
        instance: String,
        /// What went wrong.
        reason: String,
    },
}

impl RemovalFailure {
    /// 1 when the state of the folder or git refused the removal, 2 when the
    /// tool itself failed.
    pub const fn exit_code(&self) -> u8 {
        match self {
            Self::NotLinkedWorktree(_)
            | Self::Locked(_)
            | Self::InUse { .. }
            | Self::SessionsActive { .. }
            | Self::UnsavedWork { .. }
            | Self::UnsavedWorkInSession { .. }
            | Self::ChangedSincePreview(_)
            | Self::Busy(_)
            | Self::RetryCancelled(_)
            | Self::AppNotStopped { .. }
            | Self::Git(WorktreeGitError::Rejected { .. }) => exit_code::ERROR,
            Self::Git(WorktreeGitError::Tool(_)) | Self::Checkout(_) => exit_code::TOOL_FAILURE,
        }
    }

    /// Why the worktree was kept, in a few words, for `ds ls`: process names
    /// and paths only.
    pub fn kept_reason(&self) -> String {
        match self {
            Self::NotLinkedWorktree(_) => "not the root of a linked worktree".to_owned(),
            Self::Locked(_) => "locked by git".to_owned(),
            Self::InUse { processes, .. } => format!("in use by {}", describe_users(processes)),
            Self::SessionsActive { sessions, .. } => format!(
                "in use by another Claude Code session ({})",
                join_descriptions(sessions)
            ),
            Self::Git(_) => "git could not remove it".to_owned(),
            Self::UnsavedWork { .. } | Self::UnsavedWorkInSession { .. } => {
                "it holds unsaved work".to_owned()
            }
            Self::Checkout(_) => "it could not be examined".to_owned(),
            Self::ChangedSincePreview(_) | Self::RetryCancelled(_) => {
                "it changed while it was being removed".to_owned()
            }
            Self::Busy(_) => BUSY_REASON.to_owned(),
            Self::AppNotStopped { .. } => "its app could not be stopped".to_owned(),
        }
    }

    /// Why the worktree was kept, as a code of the closed vocabulary `ds ls
    /// --json` prints.
    pub fn kept_code(&self) -> KeptCode {
        match self {
            Self::NotLinkedWorktree(_) => KeptCode::MainCheckout,
            Self::Locked(_) => KeptCode::Locked,
            Self::InUse { .. } if self.names_a_session() => KeptCode::Session,
            Self::InUse { .. } => KeptCode::Process,
            Self::SessionsActive { .. } => KeptCode::Session,
            Self::Git(_) => KeptCode::GitFailed,
            Self::UnsavedWork { .. } | Self::UnsavedWorkInSession { .. } => KeptCode::UnsavedWork,
            Self::Checkout(_) => KeptCode::Unexamined,
            Self::ChangedSincePreview(_) | Self::RetryCancelled(_) => KeptCode::Changed,
            Self::Busy(_) => KeptCode::Busy,
            Self::AppNotStopped { .. } => KeptCode::AppNotStopped,
        }
    }

    /// Whether a retry that ends this way would end the same way next time, so
    /// that the removal is not tried again.
    pub const fn ends_retries(&self) -> bool {
        matches!(
            self,
            Self::NotLinkedWorktree(_)
                | Self::Git(WorktreeGitError::Rejected { .. })
                | Self::AppNotStopped { .. }
        )
    }

    fn names_a_session(&self) -> bool {
        match self {
            Self::InUse { processes, .. } => has_claude_process(processes),
            Self::SessionsActive { .. } => true,
            _ => false,
        }
    }

    /// Prints the failure on stderr. A lock or a process in use says what to
    /// do about it, so they are not prefixed with `error:`.
    pub fn announce(&self) {
        match self {
            Self::Locked(_) | Self::InUse { .. } | Self::SessionsActive { .. } => {
                eprintln!("ds: {self}");
            }
            _ => eprintln!("ds: error: {self}"),
        }
    }
}

/// `path` as one shell word, for a command the reader copies.
fn quoted(path: &Path) -> String {
    shell_quote(&path.display().to_string())
}

/// The refusal for a worktree that somebody else still uses.
fn describe_use_refusal(
    path: &Path,
    processes: &[ProcessSummary],
    sessions: &[SessionLease],
    requester: Requester,
) -> String {
    match requester {
        Requester::Session { .. } => describe_use_in_session(path, processes, sessions),
        Requester::Terminal | Requester::Retry => {
            describe_use_needing(path, processes, sessions, "--force")
        }
    }
}

/// The refusal of the hook for a worktree in use: the way out first and the
/// command to copy last, because agent view cuts the middle of the message.
fn describe_use_in_session(
    path: &Path,
    processes: &[ProcessSummary],
    sessions: &[SessionLease],
) -> String {
    let (action, state) = if holds_a_session(processes, sessions) {
        (CLOSE_SESSION_FIRST, "Still using")
    } else {
        (STOP_PROGRAMS_FIRST, "Still running in")
    };
    format!(
        "{action}. {state} this worktree: {}. Nothing was deleted. To delete it anyway, from a terminal: ds worktree rm --force {}",
        join_users(processes, sessions),
        quoted(path)
    )
}

/// The refusal a terminal gets for a worktree in use, naming `options` as what
/// to pass to remove it anyway.
pub fn describe_use_needing(
    path: &Path,
    processes: &[ProcessSummary],
    sessions: &[SessionLease],
    options: &str,
) -> String {
    format!(
        "{}. Nothing was deleted; pass {options} to delete it anyway",
        describe_use(&path.display().to_string(), processes, sessions)
    )
}

/// Who still uses `place` and what to do about them.
fn describe_use(place: &str, processes: &[ProcessSummary], sessions: &[SessionLease]) -> String {
    let users = join_users(processes, sessions);
    if !holds_a_session(processes, sessions) {
        return format!("programs still run in {place} ({users}): stop them");
    }
    let pronoun = if processes.len() + sessions.len() == 1 {
        "it"
    } else {
        "them"
    };
    format!("another Claude Code session still uses {place} ({users}): close {pronoun}")
}

fn join_users(processes: &[ProcessSummary], sessions: &[SessionLease]) -> String {
    let lists: Vec<String> = [join_summaries(processes), join_descriptions(sessions)]
        .into_iter()
        .filter(|list| !list.is_empty())
        .collect();
    lists.join(", ")
}

fn holds_a_session(processes: &[ProcessSummary], sessions: &[SessionLease]) -> bool {
    !sessions.is_empty() || has_claude_process(processes)
}

fn has_claude_process(processes: &[ProcessSummary]) -> bool {
    processes.iter().any(|process| process.comm == CLAUDE_COMM)
}

/// What a worktree holds that removing it would lose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsavedWork {
    /// Lines of `git status --porcelain`.
    pub uncommitted_changes: usize,
    /// Commits found nowhere else.
    pub unreachable_commits: usize,
}

impl UnsavedWork {
    /// Whether there is anything to lose.
    pub const fn is_empty(&self) -> bool {
        self.uncommitted_changes == 0 && self.unreachable_commits == 0
    }

    /// Whether `self` holds more of either kind than `before`.
    pub const fn has_grown_since(&self, before: &Self) -> bool {
        self.uncommitted_changes > before.uncommitted_changes
            || self.unreachable_commits > before.unreachable_commits
    }
}

/// The refusal message for a worktree that holds `work`.
pub fn describe_unsaved_work(path: &Path, work: &UnsavedWork) -> String {
    describe_unsaved_work_needing(path, work, "--force")
}

/// Like [`describe_unsaved_work`], naming `options` as what to pass to remove
/// the worktree anyway.
pub fn describe_unsaved_work_needing(path: &Path, work: &UnsavedWork, options: &str) -> String {
    format!(
        "{} has {} uncommitted change(s) and {} commit(s) found nowhere else: nothing was deleted, pass {options} to delete it anyway",
        path.display(),
        work.uncommitted_changes,
        work.unreachable_commits
    )
}

/// The refusal message for a worktree that holds `work` when a session closes
/// it: the way out is `ds worktree rm` from a terminal, not `--force`.
pub fn describe_unsaved_work_in_session(path: &Path, work: &UnsavedWork) -> String {
    format!(
        "{UNSAVED_WORK_FIRST}. This worktree has {} uncommitted change(s) and {} commit(s) found nowhere else; nothing was deleted. To review the work and delete it, from a terminal: ds worktree rm {}",
        work.uncommitted_changes,
        work.unreachable_commits,
        quoted(path)
    )
}

/// Counts what removing the worktree would lose.
pub fn count_unsaved_work(removal: &Removal) -> Result<UnsavedWork, CheckoutError> {
    count_unsaved_work_within(removal, None)
}

/// Like [`count_unsaved_work`]; with a `deadline`, every git call stops at it
/// with [`CheckoutError::Budget`].
pub fn count_unsaved_work_within(
    removal: &Removal,
    deadline: Option<Deadline>,
) -> Result<UnsavedWork, CheckoutError> {
    let branch_to_delete = if is_branch_deletable(removal) {
        removal.branch.as_deref()
    } else {
        None
    };
    Ok(UnsavedWork {
        uncommitted_changes: uncommitted_change_count(&removal.path, deadline)?,
        unreachable_commits: unreachable_commit_count(&removal.path, branch_to_delete, deadline)?,
    })
}

/// The processes that use a worktree, for a message: names the other Claude
/// Code session when one of them is its `claude` process.
pub fn describe_users(processes: &[ProcessSummary]) -> String {
    let list = join_summaries(processes);
    if has_claude_process(processes) {
        return format!("another Claude Code session ({list})");
    }
    list
}

/// What removing a worktree needs to know before the folder is gone.
#[derive(Debug, Clone)]
pub struct Removal {
    /// The canonical root of the linked worktree.
    pub path: PathBuf,
    /// The root of the main worktree of the repository.
    pub main_root: PathBuf,
    /// The branch checked out in the worktree; `None` when `HEAD` is detached.
    pub branch: Option<String>,
}

/// The registry entry of a worktree, with the machine files it came from.
pub struct RegisteredInstance {
    machine: Machine,
    record: InstanceRecord,
}

impl RegisteredInstance {
    /// The registry entry.
    pub const fn record(&self) -> &InstanceRecord {
        &self.record
    }
}

/// A worktree that passed the checks without side effect.
pub struct PreparedRemoval {
    /// The worktree.
    pub removal: Removal,
    /// Its instance, when one is registered for the path.
    pub instance: Option<RegisteredInstance>,
}

impl PreparedRemoval {
    /// What ties processes to the instance; `None` without an instance.
    pub fn scope(&self) -> Option<InstanceScope> {
        self.instance
            .as_ref()
            .map(|instance| scope_of(&instance.record))
    }
}

/// The name and ports that tie a process to `instance`.
pub fn scope_of(instance: &InstanceRecord) -> InstanceScope {
    InstanceScope {
        name: instance.name.clone(),
        ports: instance
            .ports
            .iter()
            .map(|assigned| assigned.port)
            .collect(),
        marker: ProcessMarker::Instance,
    }
}

/// Checks that `path` (canonical) is the root of a linked worktree and reads
/// its registry entry. Nothing is changed.
pub fn prepare_removal(path: PathBuf) -> Result<PreparedRemoval, RemovalFailure> {
    let removal = locate_removal(path)?;
    let instance = known_instance(&removal.path);
    Ok(PreparedRemoval { removal, instance })
}

/// Fails unless git lists a worktree at exactly this path (a copied folder
/// is not one), and fails when that worktree is locked.
pub fn ensure_listed_and_unlocked(removal: &Removal) -> Result<(), RemovalFailure> {
    let listed = list_worktrees(&removal.main_root)?;
    let Some(entry) = listed.iter().find(|entry| entry.is_at(&removal.path)) else {
        return Err(RemovalFailure::NotLinkedWorktree(removal.path.clone()));
    };
    if entry.is_locked {
        return Err(RemovalFailure::Locked(removal.path.clone()));
    }
    Ok(())
}

/// What a removal acts through: Docker, the systemd user manager, the
/// processes of the machine, the state directory (where the session leases
/// are), who asks, and whether the check for somebody else's processes and
/// sessions is skipped.
pub struct RemovalContext<'a> {
    /// Deletes the instance's containers, volumes and networks.
    pub runner: &'a dyn ComposeRunner,
    /// Stops the app of the instance.
    pub units: &'a dyn UnitManager,
    /// The cgroup tree, where the app is killed when no manager answers.
    pub cgroup_root: &'a Path,
    /// Finds and stops processes, and tells which sessions run.
    pub processes: &'a dyn ProcessControl,
    /// Where the session leases of the worktrees are kept.
    pub state_directory: &'a Path,
    /// Whoever asked for the removal.
    pub requester: Requester,
    /// Skips the checks for somebody else's processes and sessions
    /// (`ds worktree rm --force`).
    pub is_forced: bool,
    /// What the worktree held when it was shown, for a removal that must not
    /// delete work saved since; the hook shows an empty worktree, since it
    /// refuses one that holds work. `None` for tests that show nothing.
    pub shown_work: Option<UnsavedWork>,
    /// When the removal is killed from outside (the hook): the counts of
    /// unsaved work stop there, and a count that cannot finish refuses the
    /// removal. `None` for `ds worktree rm`.
    pub deadline: Option<Deadline>,
    /// How long the first check of use waits for a session that is still
    /// exiting; zero checks once.
    pub session_exit_grace: Duration,
}

/// Removes the worktree at `path` (canonical) for the `WorktreeRemove` hook:
/// the whole sequence. `claude_pid` is `CLAUDE_PID` from the hook environment;
/// `state_directory` holds the session leases.
pub fn remove_linked_worktree(
    path: PathBuf,
    claude_pid: Option<i32>,
    state_directory: &Path,
) -> Result<(), RemovalFailure> {
    let waiting = Waiting {
        deadline: Some(Deadline::starting_now(HOOK_REMOVAL_BUDGET)),
        session_exit_grace: SESSION_EXIT_GRACE,
    };
    let requester = Requester::Session { claude_pid };
    remove_unconfirmed(path, requester, state_directory, waiting)
}

/// Removes the worktree at `path` (canonical) again after a refusal, with every
/// check of the first time. The caller holds the lock of the worktree.
pub fn remove_again(path: PathBuf, state_directory: &Path) -> Result<(), RemovalFailure> {
    let waiting = Waiting {
        deadline: None,
        session_exit_grace: Duration::ZERO,
    };
    remove_unconfirmed(path, Requester::Retry, state_directory, waiting)
}

/// How long a removal may take and how long it waits for a session.
#[derive(Clone, Copy)]
struct Waiting {
    deadline: Option<Deadline>,
    session_exit_grace: Duration,
}

/// A removal nobody confirms on a screen: it never forces and refuses unsaved
/// work.
fn remove_unconfirmed(
    path: PathBuf,
    requester: Requester,
    state_directory: &Path,
    waiting: Waiting,
) -> Result<(), RemovalFailure> {
    let prepared = prepare_removal(path)?;
    let runner = match requester {
        Requester::Retry => DockerRunner::for_unattended(),
        Requester::Terminal | Requester::Session { .. } => DockerRunner::from_environment(),
    };
    let units = SystemdUserManager::new();
    let context = RemovalContext {
        runner: &runner,
        units: &units,
        cgroup_root: Path::new(SYSTEM_CGROUP_ROOT),
        processes: &SystemProcesses,
        state_directory,
        requester,
        is_forced: false,
        shown_work: Some(NO_WORK_SHOWN),
        deadline: waiting.deadline,
        session_exit_grace: waiting.session_exit_grace,
    };
    remove_prepared(&prepared, &context)
}

/// Removes a prepared worktree for `ds worktree rm`.
pub fn remove_from_terminal(
    prepared: &PreparedRemoval,
    is_forced: bool,
    shown_work: UnsavedWork,
    state_directory: &Path,
) -> Result<(), RemovalFailure> {
    let runner = DockerRunner::from_environment();
    let units = SystemdUserManager::new();
    let context = RemovalContext {
        runner: &runner,
        units: &units,
        cgroup_root: Path::new(SYSTEM_CGROUP_ROOT),
        processes: &SystemProcesses,
        state_directory,
        requester: Requester::Terminal,
        is_forced,
        shown_work: Some(shown_work),
        deadline: None,
        session_exit_grace: Duration::ZERO,
    };
    remove_prepared(prepared, &context)
}

/// Runs the steps 1 (lock and use checks) to 5 on a prepared worktree.
pub fn remove_prepared(
    prepared: &PreparedRemoval,
    context: &RemovalContext,
) -> Result<(), RemovalFailure> {
    let removal = &prepared.removal;
    ensure_listed_and_unlocked(removal)?;
    ensure_not_in_use_once_sessions_exited(prepared, context)?;
    ensure_no_unconfirmed_loss(removal, context)?;
    ensure_retry_still_wanted(prepared, context)?;
    stop_app_of_instance(prepared, context)?;
    stop_processes(prepared, context.processes);
    ensure_not_in_use(prepared, context)?;
    ensure_no_new_work(removal, context)?;
    ensure_retry_still_wanted(prepared, context)?;
    remove_git_worktree(removal, context.deadline)?;
    if let Some(instance) = &prepared.instance {
        forget_instance(&instance.machine, &instance.record, context);
    }
    delete_branch_when_merged(removal);
    Ok(())
}

/// A retry goes on only while the note that asks for it is still there for the
/// commit the worktree is on: a session, a start or a commit since then takes
/// the request back. Use is checked again with it, last.
fn ensure_retry_still_wanted(
    prepared: &PreparedRemoval,
    context: &RemovalContext,
) -> Result<(), RemovalFailure> {
    if context.requester != Requester::Retry {
        return Ok(());
    }
    let path = &prepared.removal.path;
    let commit = head_commit(path)?;
    let is_wanted = WorktreeKey::of(path)
        .and_then(|key| kept_worktrees::read(context.state_directory, &key))
        .is_some_and(|kept| kept.is_awaiting_retry() && kept.commit == Some(commit));
    if !is_wanted {
        return Err(RemovalFailure::RetryCancelled(path.clone()));
    }
    ensure_not_in_use(prepared, context)
}

/// A session closing the worktree and a retry never delete unsaved work: it is
/// counted before anything is stopped, and a non-empty count refuses the
/// removal. A terminal shows the work and asks first.
fn ensure_no_unconfirmed_loss(
    removal: &Removal,
    context: &RemovalContext,
) -> Result<(), RemovalFailure> {
    if context.is_forced || context.requester == Requester::Terminal {
        return Ok(());
    }
    let work = count_unsaved_work_within(removal, context.deadline)?;
    if work.is_empty() {
        return Ok(());
    }
    Err(unsaved_work_failure(removal, work, context.requester))
}

fn unsaved_work_failure(
    removal: &Removal,
    work: UnsavedWork,
    requester: Requester,
) -> RemovalFailure {
    let path = removal.path.clone();
    match requester {
        Requester::Session { .. } => RemovalFailure::UnsavedWorkInSession { path, work },
        Requester::Terminal | Requester::Retry => RemovalFailure::UnsavedWork { path, work },
    }
}

/// Counts again right before the deletion: stopping the processes takes
/// seconds, and work saved meanwhile must not be deleted unseen.
fn ensure_no_new_work(removal: &Removal, context: &RemovalContext) -> Result<(), RemovalFailure> {
    let Some(shown) = context.shown_work.filter(|_| !context.is_forced) else {
        return Ok(());
    };
    let work = count_unsaved_work_within(removal, context.deadline)?;
    if !work.has_grown_since(&shown) {
        return Ok(());
    }
    Err(unsaved_work_failure(removal, work, context.requester))
}

fn ensure_not_in_use(
    prepared: &PreparedRemoval,
    context: &RemovalContext,
) -> Result<(), RemovalFailure> {
    if context.is_forced {
        return Ok(());
    }
    ensure_no_foreign_process(prepared, context)?;
    ensure_no_other_session(prepared, context)
}

/// Like [`ensure_not_in_use`], checking again for at most the grace of
/// `context` once a session was seen among what refuses: it may be exiting. The
/// wait then goes on whatever still refuses, because the children of a session
/// can outlive it for a moment.
fn ensure_not_in_use_once_sessions_exited(
    prepared: &PreparedRemoval,
    context: &RemovalContext,
) -> Result<(), RemovalFailure> {
    let grace = Deadline::starting_now(context.session_exit_grace);
    let mut has_seen_a_session = false;
    loop {
        let Err(failure) = ensure_not_in_use(prepared, context) else {
            return Ok(());
        };
        if grace.is_exhausted() {
            return Err(failure);
        }
        has_seen_a_session = has_seen_a_session
            || failure.names_a_session()
            || !other_sessions_holding(prepared, context).is_empty();
        if !has_seen_a_session {
            return Err(failure);
        }
        thread::sleep(grace.remaining().min(SESSION_EXIT_POLL));
    }
}

fn ensure_no_foreign_process(
    prepared: &PreparedRemoval,
    context: &RemovalContext,
) -> Result<(), RemovalFailure> {
    let path = &prepared.removal.path;
    let processes = context
        .processes
        .foreign(path, prepared.scope().as_ref(), context.requester);
    if processes.is_empty() {
        return Ok(());
    }
    Err(RemovalFailure::InUse {
        path: path.clone(),
        processes,
        requester: context.requester,
    })
}

/// The live leases of sessions other than the one that closes (none of them
/// is "own" for a terminal) refuse the removal. Dead leases are deleted.
fn ensure_no_other_session(
    prepared: &PreparedRemoval,
    context: &RemovalContext,
) -> Result<(), RemovalFailure> {
    let sessions = other_sessions_holding(prepared, context);
    if sessions.is_empty() {
        return Ok(());
    }
    Err(RemovalFailure::SessionsActive {
        path: prepared.removal.path.clone(),
        sessions,
        requester: context.requester,
    })
}

fn other_sessions_holding(
    prepared: &PreparedRemoval,
    context: &RemovalContext,
) -> Vec<SessionLease> {
    let Some(key) = WorktreeKey::of(&prepared.removal.path) else {
        return Vec::new();
    };
    live_other_sessions(
        context.state_directory,
        &key,
        context.processes,
        context.requester,
    )
}

/// The live leases of the worktree of `key` held by sessions other than
/// `requester`'s own. Dead leases are deleted on the way.
pub fn live_other_sessions(
    state_directory: &Path,
    key: &WorktreeKey,
    processes: &dyn ProcessControl,
    requester: Requester,
) -> Vec<SessionLease> {
    let own = processes.own_session(requester);
    let is_alive = |session| processes.is_session_alive(session);
    session_leases::live(state_directory, key, &is_alive)
        .into_iter()
        .filter(|lease| Some(lease.session) != own)
        .collect()
}

fn locate_removal(path: PathBuf) -> Result<Removal, RemovalFailure> {
    let checkout = Checkout::locate(&path)?;
    let Some(main_root) = checkout.main_root.clone() else {
        return Err(RemovalFailure::NotLinkedWorktree(path));
    };
    if !checkout.is_git || checkout.root != path {
        return Err(RemovalFailure::NotLinkedWorktree(path));
    }
    let branch = current_branch(&path)?;
    Ok(Removal {
        path,
        main_root,
        branch,
    })
}

/// The registry entry of the worktree at `path`, when there is one.
pub fn known_instance(path: &Path) -> Option<RegisteredInstance> {
    match find_instance(path) {
        Ok(found) => found,
        Err(error) => {
            eprintln!(
                "ds: warning: could not read the registry for {}: {error}; ds prune cleans it later",
                path.display()
            );
            None
        }
    }
}

fn find_instance(path: &Path) -> Result<Option<RegisteredInstance>, ToolError> {
    let machine = Machine::from_process()?;
    let record = machine.store.read()?.find(path).cloned();
    Ok(record.map(|record| RegisteredInstance { machine, record }))
}

/// Stops the app of the instance, when there is one: a worktree is never
/// removed under a running app.
fn stop_app_of_instance(
    prepared: &PreparedRemoval,
    context: &RemovalContext,
) -> Result<(), RemovalFailure> {
    let Some(instance) = &prepared.instance else {
        return Ok(());
    };
    let is_app_loaded = context
        .units
        .state(&unit_name(&instance.record.name))
        .is_ok_and(|state| state.is_loaded);
    let has_too_little_time = context
        .deadline
        .is_some_and(|deadline| deadline.remaining() < APP_STOP_MINIMUM_REMAINING);
    if is_app_loaded && has_too_little_time {
        return Err(RemovalFailure::AppNotStopped {
            instance: instance.record.name.clone(),
            reason: "not enough time left to stop it".to_owned(),
        });
    }
    stop_app(context.units, context.cgroup_root, &instance.record.name).map_err(|error| {
        RemovalFailure::AppNotStopped {
            instance: instance.record.name.clone(),
            reason: error.to_string(),
        }
    })
}

fn stop_processes(prepared: &PreparedRemoval, processes: &dyn ProcessControl) {
    let path = &prepared.removal.path;
    let scope = prepared.scope();
    if scope.is_none() {
        print_still_running(processes.find(path, None).still_running_line(path));
        return;
    }
    let stopped = processes.stop(path, scope.as_ref());
    for line in stopped.report.stopped_lines() {
        eprintln!("{line}");
    }
    for survivor in &stopped.survivors {
        eprintln!("ds: warning: {survivor} did not stop");
    }
    print_still_running(stopped.report.still_running_line(path));
}

fn print_still_running(line: Option<String>) {
    if let Some(line) = line {
        eprintln!("{line}");
    }
}

fn remove_git_worktree(
    removal: &Removal,
    deadline: Option<Deadline>,
) -> Result<(), RemovalFailure> {
    match remove_worktree(&removal.main_root, &removal.path, deadline) {
        Ok(()) => Ok(()),
        Err(WorktreeGitError::Rejected { .. }) => accept_partial_removal(removal),
        Err(error) => Err(error.into()),
    }
}

fn accept_partial_removal(removal: &Removal) -> Result<(), RemovalFailure> {
    let listed = list_worktrees(&removal.main_root)?;
    if listed.iter().any(|entry| entry.is_at(&removal.path)) {
        return Err(WorktreeGitError::Rejected {
            command: REMOVE_COMMAND,
        }
        .into());
    }
    if removal.path.exists() {
        eprintln!(
            "ds: warning: git left {} on disk; remove it by hand",
            removal.path.display()
        );
    }
    Ok(())
}

fn forget_instance(machine: &Machine, instance: &InstanceRecord, context: &RemovalContext) {
    if let Err(error) = stop_app(context.units, context.cgroup_root, &instance.name) {
        eprintln!(
            "ds: warning: the app of {} could not be stopped again ({error}); its registry entry stays, ds prune cleans it later",
            instance.name
        );
        return;
    }
    if let Err(error) = delete_project_data(context.runner, &instance.name) {
        eprintln!(
            "ds: warning: could not delete the containers and volumes of {} ({error}); its registry entry stays, ds prune cleans it later",
            instance.name
        );
        return;
    }
    if let Err(error) = release_shared(machine, instance, context.deadline) {
        eprintln!(
            "ds: warning: could not drop the database of {} on a shared server ({error}); its registry entry stays, ds prune cleans it later",
            instance.name
        );
        return;
    }
    let forgotten = machine.store.locked(LOCK_TIMEOUT, |locked| {
        locked.apply(&[RegistryChange::RemoveInstance(instance.path.clone())])
    });
    if let Err(error) = forgotten {
        eprintln!(
            "ds: warning: could not forget {}: {error}; ds prune cleans it later",
            instance.name
        );
        return;
    }
    remove_checkout_entries(machine.paths.state_directory(), &instance.path);
    forget_fingerprint(machine.paths.state_directory(), &instance.name);
}

/// Whether `delete_branch_when_merged` would delete the branch of `removal`.
pub fn is_branch_deletable(removal: &Removal) -> bool {
    let Some(branch) = &removal.branch else {
        return false;
    };
    is_named_like_folder(removal, branch) && is_merged(&removal.main_root, branch).unwrap_or(false)
}

/// Whether the branch is merged into what the main checkout has, or into the
/// base it was created from: a lot branch receives the work without ever being
/// checked out there.
fn is_merged(main_root: &Path, branch: &str) -> Result<bool, CheckoutError> {
    if is_branch_merged(main_root, branch)? {
        return Ok(true);
    }
    let Some(base) = recorded_base(main_root, branch)? else {
        return Ok(false);
    };
    let branch_reference = format!("refs/heads/{branch}");
    is_ancestor(main_root, &branch_reference, &format!("refs/heads/{base}"))
}

/// The base of `branch`, when it is another branch that still exists.
fn recorded_base(main_root: &Path, branch: &str) -> Result<Option<String>, CheckoutError> {
    let Some(base) = read_config(main_root, &base_config_key(branch))? else {
        return Ok(None);
    };
    let is_usable = base != branch && branch_exists(main_root, &base, None)?;
    Ok(is_usable.then_some(base))
}

fn is_named_like_folder(removal: &Removal, branch: &str) -> bool {
    removal.path.file_name().and_then(|name| name.to_str()) == Some(branch)
}

fn delete_branch_when_merged(removal: &Removal) {
    let Some(branch) = &removal.branch else {
        return;
    };
    if !is_named_like_folder(removal, branch) {
        eprintln!("ds: kept branch {branch}: not the branch of this worktree");
        return;
    }
    match is_merged(&removal.main_root, branch) {
        Ok(true) => delete_merged(removal, branch),
        Ok(false) => eprintln!(
            "ds: kept branch {branch}: not merged into {}",
            describe_merge_targets(&removal.main_root, branch)
        ),
        Err(error) => eprintln!("ds: warning: could not check branch {branch}: {error}"),
    }
}

fn describe_merge_targets(main_root: &Path, branch: &str) -> String {
    let main_branch = current_branch(main_root)
        .ok()
        .flatten()
        .unwrap_or_else(|| DETACHED_HEAD_NAME.to_owned());
    match recorded_base(main_root, branch).ok().flatten() {
        Some(base) if base != main_branch => format!("{main_branch} nor into {base}"),
        _ => main_branch,
    }
}

fn delete_merged(removal: &Removal, branch: &str) {
    if let Err(error) = delete_branch(&removal.main_root, branch) {
        eprintln!("ds: warning: could not delete branch {branch}: {error}");
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::process::Command;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::app_unit::testing::FakeUnits;
    use crate::app_unit::unit_name;
    use crate::compose::runner::testing::FakeComposeRunner;
    use crate::discovery::PortKind;
    use crate::instance_processes::{ProcessReport, SessionProcess, StopReport};
    use crate::paths::{DevslotPaths, PathVariables};
    use crate::port_range::PortRange;
    use crate::registry::record::{AssignedPort, PortDetail};
    use crate::registry::store::RegistryStore;

    const INSTANCE_NAME: &str = "app-feat-3f2a";
    const NEIGHBOUR_NAME: &str = "app-other-9c1d";

    struct FakeProcesses {
        foreign_answers: RefCell<VecDeque<Vec<ProcessSummary>>>,
        stop_calls: Cell<u32>,
        file_created_on_stop: Option<PathBuf>,
        pause_on_stop: Option<Duration>,
        live_sessions: Vec<SessionProcess>,
        own_session: Option<SessionProcess>,
    }

    impl FakeProcesses {
        fn answering(answers: Vec<Vec<ProcessSummary>>) -> Self {
            Self {
                foreign_answers: RefCell::new(answers.into()),
                stop_calls: Cell::new(0),
                file_created_on_stop: None,
                pause_on_stop: None,
                live_sessions: Vec::new(),
                own_session: None,
            }
        }

        fn with_live_sessions(mut self, sessions: Vec<SessionProcess>) -> Self {
            self.live_sessions = sessions;
            self
        }

        fn running_as(mut self, session: SessionProcess) -> Self {
            self.own_session = Some(session);
            self
        }

        fn pausing_on_stop(mut self, pause: Duration) -> Self {
            self.pause_on_stop = Some(pause);
            self
        }

        fn creating_on_stop(mut self, file: PathBuf) -> Self {
            self.file_created_on_stop = Some(file);
            self
        }
    }

    impl ProcessControl for FakeProcesses {
        fn find(&self, _worktree: &Path, _scope: Option<&InstanceScope>) -> ProcessReport {
            ProcessReport::default()
        }

        fn stop(&self, _worktree: &Path, _scope: Option<&InstanceScope>) -> StopReport {
            self.stop_calls.set(self.stop_calls.get() + 1);
            if let Some(pause) = self.pause_on_stop {
                std::thread::sleep(pause);
            }
            if let Some(file) = &self.file_created_on_stop {
                std::fs::write(file, "saved while stopping").unwrap();
            }
            StopReport::default()
        }

        fn foreign(
            &self,
            _worktree: &Path,
            _scope: Option<&InstanceScope>,
            _requester: Requester,
        ) -> Vec<ProcessSummary> {
            self.foreign_answers
                .borrow_mut()
                .pop_front()
                .unwrap_or_default()
        }

        fn is_session_alive(&self, session: SessionProcess) -> bool {
            self.live_sessions.contains(&session)
        }

        fn own_session(&self, requester: Requester) -> Option<SessionProcess> {
            self.own_session
                .filter(|_| matches!(requester, Requester::Session { .. }))
        }
    }

    const fn session_process(pid: i32) -> SessionProcess {
        SessionProcess {
            pid,
            start_time: 70,
        }
    }

    fn other_session() -> Vec<ProcessSummary> {
        vec![ProcessSummary {
            pid: 1234,
            comm: "claude".to_owned(),
        }]
    }

    fn git(directory: &Path, arguments: &[&str]) {
        let status = Command::new("git")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(arguments)
            .current_dir(directory)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .status()
            .unwrap();
        assert!(status.success(), "git {arguments:?} failed");
    }

    fn record(path: &Path, name: &str, slot: u32, port: u16) -> InstanceRecord {
        InstanceRecord {
            path: path.to_path_buf(),
            name: name.to_owned(),
            slot,
            range: PortRange {
                first: port,
                last: port + 9,
            },
            ports: vec![AssignedPort {
                variable: "PORT".to_owned(),
                port,
                detail: PortDetail {
                    kind: PortKind::Web,
                    service: None,
                    target: None,
                    default: None,
                },
            }],
            host: format!("{name}.localhost"),
            web_port_variable: None,
            origin: None,
            services: None,
            shared: Vec::new(),
            is_host_unsaved: false,
            note: crate::worktree_note::WorktreeNote::default(),
        }
    }

    struct Fixture {
        _folder: tempfile::TempDir,
        main: PathBuf,
        prepared: PreparedRemoval,
    }

    fn fixture() -> Fixture {
        let folder = tempfile::tempdir().unwrap();
        let base = folder.path().canonicalize().unwrap();
        let main = base.join("main");
        let worktree = base.join("worktrees/feat");
        std::fs::create_dir_all(&main).unwrap();
        git(&main, &["init", "-q", "-b", "main"]);
        git(&main, &["commit", "-q", "--allow-empty", "-m", "first"]);
        git(
            &main,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feat",
                worktree.to_str().unwrap(),
            ],
        );
        let home = base.join("home");
        let paths = DevslotPaths::from_variables(&PathVariables {
            config_home: Some(home.join("config").into()),
            state_home: Some(home.join("state").into()),
            home: Some(home.into()),
        })
        .unwrap();
        let machine = Machine {
            store: RegistryStore::new(paths.clone()),
            paths,
        };
        let instance = record(&worktree, INSTANCE_NAME, 1, 20_050);
        let neighbour = record(&base.join("other"), NEIGHBOUR_NAME, 2, 20_060);
        machine
            .store
            .locked(LOCK_TIMEOUT, |locked| {
                locked.apply(&[
                    RegistryChange::SaveInstance(instance.clone()),
                    RegistryChange::SaveInstance(neighbour),
                ])
            })
            .unwrap();
        let prepared = PreparedRemoval {
            removal: Removal {
                path: worktree,
                main_root: main.clone(),
                branch: Some("feat".to_owned()),
            },
            instance: Some(RegisteredInstance {
                machine,
                record: instance,
            }),
        };
        Fixture {
            _folder: folder,
            main,
            prepared,
        }
    }

    impl Fixture {
        fn state_directory(&self) -> &Path {
            self.prepared
                .instance
                .as_ref()
                .unwrap()
                .machine
                .paths
                .state_directory()
        }

        fn key(&self) -> WorktreeKey {
            WorktreeKey::of(&self.prepared.removal.path).unwrap()
        }

        fn write_lease(&self, session: SessionProcess, session_id: Option<&str>) {
            session_leases::write(self.state_directory(), &self.key(), session, session_id)
                .unwrap();
        }

        fn lease_count(&self) -> usize {
            session_leases::live(self.state_directory(), &self.key(), &|_| true).len()
        }

        fn is_listed(&self) -> bool {
            list_worktrees(&self.main)
                .unwrap()
                .iter()
                .any(|entry| entry.is_at(&self.prepared.removal.path))
        }

        fn registered_names(&self) -> Vec<String> {
            let machine = &self.prepared.instance.as_ref().unwrap().machine;
            machine
                .store
                .read()
                .unwrap()
                .instances
                .iter()
                .map(|instance| instance.name.clone())
                .collect()
        }
    }

    fn runner() -> FakeComposeRunner {
        FakeComposeRunner::default()
            .with_project_containers(vec!["container-1".to_owned()])
            .with_volumes(vec!["volume-1".to_owned()])
    }

    fn deletion_commands(runner: &FakeComposeRunner) -> Vec<&'static str> {
        runner
            .calls()
            .iter()
            .map(|call| call.command)
            .filter(|command| matches!(*command, "docker rm" | "volume rm" | "network rm"))
            .collect()
    }

    fn removal_context<'a>(
        runner: &'a FakeComposeRunner,
        processes: &'a FakeProcesses,
        requester: Requester,
        is_forced: bool,
        state_directory: &'a Path,
    ) -> RemovalContext<'a> {
        RemovalContext {
            runner,
            units: no_units(),
            cgroup_root: Path::new(MISSING_CGROUP_ROOT),
            processes,
            state_directory,
            requester,
            is_forced,
            shown_work: None,
            deadline: None,
            session_exit_grace: Duration::ZERO,
        }
    }

    const HOOK: Requester = Requester::Session { claude_pid: None };
    const MISSING_CGROUP_ROOT: &str = "/nonexistent/cgroup";

    fn no_units() -> &'static FakeUnits {
        Box::leak(Box::new(FakeUnits::default()))
    }

    #[test]
    fn should_refuse_and_change_nothing_when_another_session_uses_the_worktree() {
        let fixture = fixture();
        let runner = runner();
        let processes = FakeProcesses::answering(vec![other_session()]);

        let failure = remove_prepared(
            &fixture.prepared,
            &removal_context(&runner, &processes, HOOK, false, fixture.state_directory()),
        )
        .unwrap_err();

        assert!(matches!(failure, RemovalFailure::InUse { .. }));
        assert_eq!(failure.exit_code(), exit_code::ERROR);
        assert_eq!(processes.stop_calls.get(), 0);
        assert_eq!(deletion_commands(&runner), Vec::<&str>::new());
        assert_eq!(
            fixture.registered_names(),
            vec![INSTANCE_NAME, NEIGHBOUR_NAME]
        );
        assert!(fixture.is_listed());
    }

    #[test]
    fn should_refuse_and_change_nothing_when_a_process_appears_while_the_targets_stop() {
        let fixture = fixture();
        let runner = runner();
        let processes = FakeProcesses::answering(vec![Vec::new(), other_session()]);

        let failure = remove_prepared(
            &fixture.prepared,
            &removal_context(&runner, &processes, HOOK, false, fixture.state_directory()),
        )
        .unwrap_err();

        assert!(matches!(failure, RemovalFailure::InUse { .. }));
        assert_eq!(processes.stop_calls.get(), 1);
        assert_eq!(deletion_commands(&runner), Vec::<&str>::new());
        assert_eq!(
            fixture.registered_names(),
            vec![INSTANCE_NAME, NEIGHBOUR_NAME]
        );
        assert!(fixture.is_listed());
    }

    #[test]
    fn should_remove_the_worktree_and_keep_the_neighbour_instance_when_nobody_else_uses_it() {
        let fixture = fixture();
        let runner = runner();
        let processes = FakeProcesses::answering(Vec::new());

        remove_prepared(
            &fixture.prepared,
            &removal_context(&runner, &processes, HOOK, false, fixture.state_directory()),
        )
        .unwrap();

        assert_eq!(deletion_commands(&runner), vec!["docker rm", "volume rm"]);
        assert!(
            runner
                .calls()
                .iter()
                .all(|call| call.project != NEIGHBOUR_NAME)
        );
        assert_eq!(fixture.registered_names(), vec![NEIGHBOUR_NAME]);
        assert!(!fixture.is_listed());
    }

    fn context_with_units<'a>(
        runner: &'a FakeComposeRunner,
        processes: &'a FakeProcesses,
        units: &'a FakeUnits,
        state_directory: &'a Path,
    ) -> RemovalContext<'a> {
        RemovalContext {
            units,
            ..removal_context(runner, processes, HOOK, false, state_directory)
        }
    }

    #[test]
    fn should_stop_the_app_of_the_instance_and_keep_the_app_of_the_neighbour_when_it_removes_the_worktree()
     {
        let fixture = fixture();
        let runner = runner();
        let processes = FakeProcesses::answering(Vec::new());
        let units = FakeUnits::default()
            .with_running(&unit_name(INSTANCE_NAME))
            .with_running(&unit_name(NEIGHBOUR_NAME));

        remove_prepared(
            &fixture.prepared,
            &context_with_units(&runner, &processes, &units, fixture.state_directory()),
        )
        .unwrap();

        assert!(!units.holds(&unit_name(INSTANCE_NAME)));
        assert!(units.holds(&unit_name(NEIGHBOUR_NAME)));
    }

    #[test]
    fn should_leave_the_app_running_when_the_removal_is_refused_because_another_session_uses_the_worktree()
     {
        let fixture = fixture();
        let runner = runner();
        let processes = FakeProcesses::answering(vec![other_session()]);
        let units = FakeUnits::default().with_running(&unit_name(INSTANCE_NAME));

        let failure = remove_prepared(
            &fixture.prepared,
            &context_with_units(&runner, &processes, &units, fixture.state_directory()),
        )
        .unwrap_err();

        assert!(matches!(failure, RemovalFailure::InUse { .. }));
        assert!(units.holds(&unit_name(INSTANCE_NAME)));
        assert_eq!(units.calls(), Vec::<String>::new());
    }

    #[test]
    fn should_refuse_and_change_nothing_when_too_little_of_the_hook_budget_is_left_to_stop_the_app()
    {
        let fixture = fixture();
        let runner = runner();
        let processes = FakeProcesses::answering(Vec::new());
        let units = FakeUnits::default().with_running(&unit_name(INSTANCE_NAME));
        let context = RemovalContext {
            deadline: Some(Deadline::starting_now(Duration::from_secs(5))),
            ..context_with_units(&runner, &processes, &units, fixture.state_directory())
        };

        let failure = remove_prepared(&fixture.prepared, &context).unwrap_err();

        assert!(matches!(failure, RemovalFailure::AppNotStopped { .. }));
        assert!(units.holds(&unit_name(INSTANCE_NAME)));
        assert_nothing_changed(&fixture, &runner);
    }

    #[test]
    fn should_refuse_and_change_nothing_when_the_app_cannot_be_stopped() {
        let fixture = fixture();
        let runner = runner();
        let processes = FakeProcesses::answering(Vec::new());
        let units = FakeUnits::default()
            .with_running(&unit_name(INSTANCE_NAME))
            .with_failing_stop();

        let failure = remove_prepared(
            &fixture.prepared,
            &context_with_units(&runner, &processes, &units, fixture.state_directory()),
        )
        .unwrap_err();

        assert!(matches!(failure, RemovalFailure::AppNotStopped { .. }));
        assert_eq!(failure.exit_code(), exit_code::ERROR);
        assert_nothing_changed(&fixture, &runner);
    }

    #[test]
    fn should_leave_no_app_behind_when_an_up_starts_it_again_while_the_worktree_is_removed() {
        let fixture = fixture();
        let runner = runner();
        let processes = FakeProcesses::answering(Vec::new());
        let unit = unit_name(INSTANCE_NAME);
        let units = FakeUnits::default()
            .with_running(&unit)
            .with_unit_started_again_after_first_stop(&unit);

        remove_prepared(
            &fixture.prepared,
            &context_with_units(&runner, &processes, &units, fixture.state_directory()),
        )
        .unwrap();

        assert!(!units.holds(&unit));
        assert_eq!(fixture.registered_names(), vec![NEIGHBOUR_NAME]);
    }

    #[test]
    fn should_keep_the_registry_entry_and_the_docker_data_when_the_last_stop_of_the_app_fails() {
        let fixture = fixture();
        let runner = runner();
        let processes = FakeProcesses::answering(Vec::new());
        let units = FakeUnits::default()
            .with_running(&unit_name(INSTANCE_NAME))
            .with_failing_stop_from(2);

        remove_prepared(
            &fixture.prepared,
            &context_with_units(&runner, &processes, &units, fixture.state_directory()),
        )
        .unwrap();

        assert_eq!(deletion_commands(&runner), Vec::<&str>::new());
        assert_eq!(
            fixture.registered_names(),
            vec![INSTANCE_NAME, NEIGHBOUR_NAME]
        );
        assert!(!fixture.is_listed());
    }

    #[test]
    fn should_refuse_and_delete_nothing_when_work_is_saved_while_the_processes_stop() {
        let fixture = fixture();
        let runner = runner();
        let file = fixture.prepared.removal.path.join("notes.txt");
        let processes = FakeProcesses::answering(Vec::new()).creating_on_stop(file.clone());
        let context = RemovalContext {
            shown_work: Some(UnsavedWork {
                uncommitted_changes: 0,
                unreachable_commits: 0,
            }),
            ..removal_context(
                &runner,
                &processes,
                Requester::Terminal,
                false,
                fixture.state_directory(),
            )
        };

        let failure = remove_prepared(&fixture.prepared, &context).unwrap_err();

        assert!(matches!(failure, RemovalFailure::UnsavedWork { .. }));
        assert_eq!(failure.exit_code(), exit_code::ERROR);
        assert!(failure.to_string().contains("1 uncommitted change(s)"));
        assert!(file.exists());
        assert!(fixture.is_listed());
        assert_eq!(deletion_commands(&runner), Vec::<&str>::new());
        assert_eq!(
            fixture.registered_names(),
            vec![INSTANCE_NAME, NEIGHBOUR_NAME]
        );
    }

    fn hook_context<'a>(
        runner: &'a FakeComposeRunner,
        processes: &'a FakeProcesses,
        state_directory: &'a Path,
    ) -> RemovalContext<'a> {
        RemovalContext {
            shown_work: Some(NO_WORK_SHOWN),
            ..removal_context(runner, processes, HOOK, false, state_directory)
        }
    }

    fn waiting_hook_context<'a>(
        runner: &'a FakeComposeRunner,
        processes: &'a FakeProcesses,
        state_directory: &'a Path,
        session_exit_grace: Duration,
    ) -> RemovalContext<'a> {
        RemovalContext {
            session_exit_grace,
            ..hook_context(runner, processes, state_directory)
        }
    }

    #[test]
    fn should_remove_the_worktree_when_the_claude_process_exits_while_the_hook_waits() {
        let fixture = fixture();
        let runner = runner();
        let processes = FakeProcesses::answering(vec![other_session(), other_session()]);

        remove_prepared(
            &fixture.prepared,
            &waiting_hook_context(
                &runner,
                &processes,
                fixture.state_directory(),
                Duration::from_secs(30),
            ),
        )
        .unwrap();

        assert!(!fixture.is_listed());
    }

    #[test]
    fn should_refuse_a_hook_when_the_claude_process_outlives_the_grace() {
        let fixture = fixture();
        let runner = runner();
        let processes = FakeProcesses::answering(vec![other_session(); 100]);

        let failure = remove_prepared(
            &fixture.prepared,
            &waiting_hook_context(
                &runner,
                &processes,
                fixture.state_directory(),
                Duration::from_millis(300),
            ),
        )
        .unwrap_err();

        assert!(matches!(failure, RemovalFailure::InUse { .. }));
        assert!(processes.foreign_answers.borrow().len() < 99);
        assert_nothing_changed(&fixture, &runner);
    }

    #[test]
    fn should_keep_waiting_when_a_child_outlives_the_exiting_claude_process() {
        let fixture = fixture();
        let runner = runner();
        let child = vec![ProcessSummary {
            pid: 12,
            comm: "node".to_owned(),
        }];
        let processes = FakeProcesses::answering(vec![other_session(), child]);

        remove_prepared(
            &fixture.prepared,
            &waiting_hook_context(
                &runner,
                &processes,
                fixture.state_directory(),
                Duration::from_secs(30),
            ),
        )
        .unwrap();

        assert!(!fixture.is_listed());
    }

    #[test]
    fn should_wait_when_a_program_runs_beside_the_lease_of_another_session() {
        let fixture = fixture();
        fixture.write_lease(session_process(7), Some("abc-1"));
        let runner = runner();
        let program = vec![ProcessSummary {
            pid: 12,
            comm: "node".to_owned(),
        }];
        let processes =
            FakeProcesses::answering(vec![program]).with_live_sessions(vec![session_process(7)]);

        let failure = remove_prepared(
            &fixture.prepared,
            &waiting_hook_context(
                &runner,
                &processes,
                fixture.state_directory(),
                Duration::from_millis(300),
            ),
        )
        .unwrap_err();

        assert!(matches!(failure, RemovalFailure::SessionsActive { .. }));
        assert_nothing_changed(&fixture, &runner);
    }

    #[test]
    fn should_refuse_a_hook_at_once_when_no_claude_process_uses_the_worktree() {
        let fixture = fixture();
        let runner = runner();
        let editor = vec![ProcessSummary {
            pid: 12,
            comm: "nvim".to_owned(),
        }];
        let processes = FakeProcesses::answering(vec![editor]);

        let failure = remove_prepared(
            &fixture.prepared,
            &waiting_hook_context(
                &runner,
                &processes,
                fixture.state_directory(),
                Duration::from_secs(30),
            ),
        )
        .unwrap_err();

        assert!(matches!(failure, RemovalFailure::InUse { .. }));
        assert_nothing_changed(&fixture, &runner);
    }

    fn assert_nothing_changed(fixture: &Fixture, runner: &FakeComposeRunner) {
        assert_eq!(deletion_commands(runner), Vec::<&str>::new());
        assert_eq!(
            fixture.registered_names(),
            vec![INSTANCE_NAME, NEIGHBOUR_NAME]
        );
        assert!(fixture.is_listed());
    }

    #[test]
    fn should_refuse_a_hook_and_stop_nothing_when_the_worktree_has_uncommitted_changes() {
        let fixture = fixture();
        let runner = runner();
        let file = fixture.prepared.removal.path.join("notes.txt");
        std::fs::write(&file, "unsaved").unwrap();
        let processes = FakeProcesses::answering(Vec::new());

        let failure = remove_prepared(
            &fixture.prepared,
            &hook_context(&runner, &processes, fixture.state_directory()),
        )
        .unwrap_err();

        assert!(matches!(
            failure,
            RemovalFailure::UnsavedWorkInSession { .. }
        ));
        assert_eq!(failure.exit_code(), exit_code::ERROR);
        assert_eq!(failure.kept_reason(), "it holds unsaved work");
        assert_eq!(processes.stop_calls.get(), 0);
        assert!(file.exists());
        assert_nothing_changed(&fixture, &runner);
    }

    #[test]
    fn should_tell_the_user_to_run_ds_worktree_rm_from_a_terminal_when_a_hook_refuses_unsaved_work()
    {
        let fixture = fixture();
        let runner = runner();
        let path = fixture.prepared.removal.path.clone();
        std::fs::write(path.join("notes.txt"), "unsaved").unwrap();
        let processes = FakeProcesses::answering(Vec::new());

        let failure = remove_prepared(
            &fixture.prepared,
            &hook_context(&runner, &processes, fixture.state_directory()),
        )
        .unwrap_err();

        let message = failure.to_string();
        assert!(message.contains("1 uncommitted change(s) and 0 commit(s) found nowhere else"));
        assert!(message.starts_with("unsaved work, kept: get the command with ds ls. "));
        assert!(message.ends_with(&format!(
            "To review the work and delete it, from a terminal: ds worktree rm '{}'",
            path.display()
        )));
        assert!(!message.contains("--force"));
    }

    #[test]
    fn should_refuse_a_hook_and_stop_nothing_when_a_detached_head_holds_a_new_commit() {
        let fixture = fixture();
        let runner = runner();
        let path = fixture.prepared.removal.path.clone();
        git(&path, &["checkout", "-q", "--detach"]);
        git(
            &path,
            &["commit", "-q", "--allow-empty", "-m", "unreachable"],
        );
        let processes = FakeProcesses::answering(Vec::new());

        let failure = remove_prepared(
            &fixture.prepared,
            &hook_context(&runner, &processes, fixture.state_directory()),
        )
        .unwrap_err();

        assert!(matches!(
            failure,
            RemovalFailure::UnsavedWorkInSession { work, .. } if work.unreachable_commits == 1
        ));
        assert_eq!(processes.stop_calls.get(), 0);
        assert_nothing_changed(&fixture, &runner);
    }

    #[test]
    fn should_refuse_a_hook_and_delete_nothing_when_work_appears_while_the_processes_stop() {
        let fixture = fixture();
        let runner = runner();
        let file = fixture.prepared.removal.path.join("notes.txt");
        let processes = FakeProcesses::answering(Vec::new()).creating_on_stop(file.clone());

        let failure = remove_prepared(
            &fixture.prepared,
            &hook_context(&runner, &processes, fixture.state_directory()),
        )
        .unwrap_err();

        assert!(matches!(
            failure,
            RemovalFailure::UnsavedWorkInSession { .. }
        ));
        assert_eq!(processes.stop_calls.get(), 1);
        assert!(file.exists());
        assert_nothing_changed(&fixture, &runner);
    }

    #[test]
    fn should_refuse_a_hook_and_delete_nothing_when_the_budget_is_spent_at_the_second_count() {
        let fixture = fixture();
        let runner = runner();
        let processes =
            FakeProcesses::answering(Vec::new()).pausing_on_stop(Duration::from_millis(1500));
        let context = RemovalContext {
            deadline: Some(Deadline::starting_now(Duration::from_millis(1000))),
            ..hook_context(&runner, &processes, fixture.state_directory())
        };

        let failure = remove_prepared(&fixture.prepared, &context).unwrap_err();

        assert!(matches!(
            failure,
            RemovalFailure::Checkout(CheckoutError::Budget(_))
        ));
        assert_eq!(processes.stop_calls.get(), 1);
        assert_nothing_changed(&fixture, &runner);
    }

    #[test]
    fn should_refuse_a_hook_and_delete_nothing_when_too_little_budget_is_left_for_git_to_remove() {
        let fixture = fixture();
        let runner = runner();
        let processes = FakeProcesses::answering(Vec::new());
        let context = RemovalContext {
            deadline: Some(Deadline::starting_now(Duration::from_secs(5))),
            ..hook_context(&runner, &processes, fixture.state_directory())
        };

        let failure = remove_prepared(&fixture.prepared, &context).unwrap_err();

        assert!(matches!(failure, RemovalFailure::Git(_)));
        assert_nothing_changed(&fixture, &runner);
    }

    #[test]
    fn should_remove_a_clean_worktree_when_a_hook_closes_it() {
        let fixture = fixture();
        let runner = runner();
        let processes = FakeProcesses::answering(Vec::new());

        remove_prepared(
            &fixture.prepared,
            &hook_context(&runner, &processes, fixture.state_directory()),
        )
        .unwrap();

        assert!(!fixture.is_listed());
        assert_eq!(fixture.registered_names(), vec![NEIGHBOUR_NAME]);
    }

    #[test]
    fn should_remove_a_worktree_with_uncommitted_changes_when_a_terminal_showed_them() {
        let fixture = fixture();
        let runner = runner();
        std::fs::write(fixture.prepared.removal.path.join("notes.txt"), "unsaved").unwrap();
        let processes = FakeProcesses::answering(Vec::new());
        let context = RemovalContext {
            shown_work: Some(UnsavedWork {
                uncommitted_changes: 1,
                unreachable_commits: 0,
            }),
            ..removal_context(
                &runner,
                &processes,
                Requester::Terminal,
                false,
                fixture.state_directory(),
            )
        };

        remove_prepared(&fixture.prepared, &context).unwrap();

        assert!(!fixture.is_listed());
    }

    #[test]
    fn should_remove_the_worktree_when_work_is_saved_while_the_processes_stop_and_forced() {
        let fixture = fixture();
        let runner = runner();
        let file = fixture.prepared.removal.path.join("notes.txt");
        let processes = FakeProcesses::answering(Vec::new()).creating_on_stop(file);
        let context = RemovalContext {
            shown_work: Some(UnsavedWork {
                uncommitted_changes: 0,
                unreachable_commits: 0,
            }),
            ..removal_context(
                &runner,
                &processes,
                Requester::Terminal,
                true,
                fixture.state_directory(),
            )
        };

        remove_prepared(&fixture.prepared, &context).unwrap();

        assert!(!fixture.is_listed());
    }

    #[test]
    fn should_see_work_that_grew_in_either_count() {
        let shown = UnsavedWork {
            uncommitted_changes: 2,
            unreachable_commits: 1,
        };
        let with = |uncommitted_changes, unreachable_commits| UnsavedWork {
            uncommitted_changes,
            unreachable_commits,
        };

        assert!(with(3, 1).has_grown_since(&shown));
        assert!(with(2, 2).has_grown_since(&shown));
        assert!(!with(2, 1).has_grown_since(&shown));
        assert!(!with(0, 0).has_grown_since(&shown));
    }

    #[test]
    fn should_refuse_a_hook_when_another_live_session_holds_a_lease_and_change_nothing() {
        let fixture = fixture();
        fixture.write_lease(session_process(7), Some("abc-1"));
        let runner = runner();
        let processes = FakeProcesses::answering(Vec::new())
            .with_live_sessions(vec![session_process(7), session_process(5)])
            .running_as(session_process(5));

        let failure = remove_prepared(
            &fixture.prepared,
            &removal_context(&runner, &processes, HOOK, false, fixture.state_directory()),
        )
        .unwrap_err();

        assert!(matches!(failure, RemovalFailure::SessionsActive { .. }));
        assert_eq!(failure.exit_code(), exit_code::ERROR);
        assert_eq!(
            failure.kept_reason(),
            "in use by another Claude Code session (session abc-1)"
        );
        assert_eq!(processes.stop_calls.get(), 0);
        assert_eq!(deletion_commands(&runner), Vec::<&str>::new());
        assert_eq!(fixture.lease_count(), 1);
        assert!(fixture.is_listed());
    }

    #[test]
    fn should_not_block_a_hook_on_the_lease_of_the_closing_session() {
        let fixture = fixture();
        fixture.write_lease(session_process(5), None);
        let runner = runner();
        let processes = FakeProcesses::answering(Vec::new())
            .with_live_sessions(vec![session_process(5)])
            .running_as(session_process(5));

        remove_prepared(
            &fixture.prepared,
            &removal_context(&runner, &processes, HOOK, false, fixture.state_directory()),
        )
        .unwrap();

        assert!(!fixture.is_listed());
    }

    #[test]
    fn should_block_a_terminal_on_any_live_lease_and_say_so_by_pid_without_a_session_id() {
        let fixture = fixture();
        fixture.write_lease(session_process(5), None);
        let runner = runner();
        let processes = FakeProcesses::answering(Vec::new())
            .with_live_sessions(vec![session_process(5)])
            .running_as(session_process(5));

        let failure = remove_prepared(
            &fixture.prepared,
            &removal_context(
                &runner,
                &processes,
                Requester::Terminal,
                false,
                fixture.state_directory(),
            ),
        )
        .unwrap_err();

        let message = failure.to_string();
        assert!(matches!(failure, RemovalFailure::SessionsActive { .. }));
        assert_eq!(
            message,
            format!(
                "another Claude Code session still uses {} (claude 5): close it. Nothing was deleted; pass --force to delete it anyway",
                fixture.prepared.removal.path.display()
            )
        );
        assert!(fixture.is_listed());
    }

    #[test]
    fn should_remove_the_worktree_and_delete_the_dead_lease_when_its_session_is_gone() {
        let fixture = fixture();
        fixture.write_lease(session_process(9), None);
        let runner = runner();
        let processes = FakeProcesses::answering(Vec::new());

        remove_prepared(
            &fixture.prepared,
            &removal_context(&runner, &processes, HOOK, false, fixture.state_directory()),
        )
        .unwrap();

        assert_eq!(fixture.lease_count(), 0);
        assert!(!fixture.is_listed());
    }

    #[test]
    fn should_ignore_the_leases_when_forced() {
        let fixture = fixture();
        fixture.write_lease(session_process(7), None);
        let runner = runner();
        let processes =
            FakeProcesses::answering(Vec::new()).with_live_sessions(vec![session_process(7)]);

        remove_prepared(
            &fixture.prepared,
            &removal_context(
                &runner,
                &processes,
                Requester::Terminal,
                true,
                fixture.state_directory(),
            ),
        )
        .unwrap();

        assert!(!fixture.is_listed());
    }

    #[test]
    fn should_remove_the_worktree_despite_another_session_when_forced() {
        let fixture = fixture();
        let runner = runner();
        let processes = FakeProcesses::answering(vec![other_session(), other_session()]);

        remove_prepared(
            &fixture.prepared,
            &removal_context(
                &runner,
                &processes,
                Requester::Terminal,
                true,
                fixture.state_directory(),
            ),
        )
        .unwrap();

        assert_eq!(fixture.registered_names(), vec![NEIGHBOUR_NAME]);
        assert!(!fixture.is_listed());
    }

    fn in_use(comms: &[&str], requester: Requester) -> RemovalFailure {
        let processes = (1..)
            .zip(comms)
            .map(|(pid, comm)| ProcessSummary {
                pid,
                comm: (*comm).to_owned(),
            })
            .collect();
        RemovalFailure::InUse {
            path: PathBuf::from("/x/feat"),
            processes,
            requester,
        }
    }

    #[test]
    fn should_say_to_close_the_session_first_and_end_with_the_command_when_a_hook_finds_a_claude() {
        let failure = in_use(&["claude"], HOOK);

        assert_eq!(
            failure.to_string(),
            "close the other Claude session, then delete again. Still using this worktree: 1 (claude). Nothing was deleted. To delete it anyway, from a terminal: ds worktree rm --force '/x/feat'"
        );
    }

    #[test]
    fn should_say_to_close_them_when_a_terminal_finds_a_claude_and_another_program() {
        let failure = in_use(&["claude", "nvim"], Requester::Terminal);

        assert_eq!(
            failure.to_string(),
            "another Claude Code session still uses /x/feat (1 (claude), 2 (nvim)): close them. Nothing was deleted; pass --force to delete it anyway"
        );
    }

    #[test]
    fn should_keep_the_action_within_what_agent_view_shows_when_a_hook_refuses() {
        const SHOWN_BY_AGENT_VIEW: usize = 60;
        let unsaved = RemovalFailure::UnsavedWorkInSession {
            path: PathBuf::from("/x/feat"),
            work: NO_WORK_SHOWN,
        };
        let refusals = [
            ("ds: ", in_use(&["claude"], HOOK), CLOSE_SESSION_FIRST),
            ("ds: ", in_use(&["nvim"], HOOK), STOP_PROGRAMS_FIRST),
            ("ds: error: ", unsaved, UNSAVED_WORK_FIRST),
        ];

        for (prefix, failure, action) in refusals {
            let shown: String = format!("{prefix}{failure}")
                .chars()
                .take(SHOWN_BY_AGENT_VIEW)
                .collect();

            assert!(shown.starts_with(&format!("{prefix}{action}")), "{shown}");
        }
    }

    #[test]
    fn should_say_to_stop_the_programs_first_when_a_hook_finds_no_claude() {
        let failure = in_use(&["nvim"], HOOK);

        assert_eq!(
            failure.to_string(),
            "stop the programs left here, then delete again. Still running in this worktree: 1 (nvim). Nothing was deleted. To delete it anyway, from a terminal: ds worktree rm --force '/x/feat'"
        );
    }

    #[test]
    fn should_say_to_close_the_session_first_and_end_with_the_command_when_a_hook_finds_a_lease() {
        let failure = RemovalFailure::SessionsActive {
            path: PathBuf::from("/x/feat"),
            sessions: vec![SessionLease {
                session: session_process(7),
                session_id: Some("abc-1".to_owned()),
            }],
            requester: HOOK,
        };

        assert_eq!(
            failure.to_string(),
            "close the other Claude session, then delete again. Still using this worktree: session abc-1. Nothing was deleted. To delete it anyway, from a terminal: ds worktree rm --force '/x/feat'"
        );
    }

    #[test]
    fn should_name_the_path_and_end_with_the_force_option_when_a_terminal_finds_programs() {
        let failure = in_use(&["nvim"], Requester::Terminal);

        assert_eq!(
            failure.to_string(),
            "programs still run in /x/feat (1 (nvim)): stop them. Nothing was deleted; pass --force to delete it anyway"
        );
    }

    #[test]
    fn should_exit_1_when_the_worktree_is_locked_or_not_a_linked_worktree() {
        let locked = RemovalFailure::Locked(PathBuf::from("/x"));
        let not_linked = RemovalFailure::NotLinkedWorktree(PathBuf::from("/x"));

        assert_eq!(locked.exit_code(), exit_code::ERROR);
        assert_eq!(not_linked.exit_code(), exit_code::ERROR);
    }

    #[test]
    fn should_exit_1_when_git_refuses_and_2_when_git_cannot_run() {
        let refused = RemovalFailure::Git(WorktreeGitError::Rejected {
            command: REMOVE_COMMAND,
        });
        let broken = RemovalFailure::Checkout(CheckoutError::GitTimedOut { seconds: 1 });

        assert_eq!(refused.exit_code(), exit_code::ERROR);
        assert_eq!(broken.exit_code(), exit_code::TOOL_FAILURE);
    }

    #[test]
    fn should_say_how_to_unlock_when_the_worktree_is_locked() {
        let failure = RemovalFailure::Locked(PathBuf::from("/x/it's a feat"));

        assert_eq!(
            failure.to_string(),
            "unlock it with git worktree unlock, then delete again. Git locked this worktree and nothing was deleted: git worktree unlock '/x/it'\\''s a feat'"
        );
    }
}
