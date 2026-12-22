//! `ds worktree rm --json`: the same removal as in a terminal, with one JSON
//! object on stdout, no question and no `--force`. `--dry-run` writes the
//! preview; `--yes` examines the worktree again, then removes it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::worktree_removal::{
    PreparedRemoval, RemovalFailure, UnsavedWork, count_unsaved_work_within,
    ensure_listed_and_unlocked, known_instance, live_other_sessions, prepare_removal,
    remove_from_terminal,
};
use super::worktree_rm::{
    Target, ensure_belongs_to, ensure_unchanged, identity_of, prepare_checked,
};
use super::worktree_rm_report::{
    Blocker, BranchReport, DigestInput, Findings, KeptReport, PreviewReport, REPORT_VERSION,
    ReportedProcess, SharedDatabase, blockers_of, digest_of, refusal_changed, refusal_of_blockers,
    removed_json, report_of_failure, to_line,
};
use crate::cli::args::WorktreeRmArguments;
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::deadline::Deadline;
use crate::error::ToolError;
use crate::instance_processes::{
    Requester, SystemProcesses, find_foreign_processes, find_instance_processes, is_session_alive,
};
use crate::kept_worktrees;
use crate::report::FolderState;
use crate::session_leases;
use crate::session_records;
use crate::worktree_identity::WorktreeIdentity;
use crate::worktree_lock::{LockPurpose, WorktreeKey, WorktreeLock};

/// How long the counts of unsaved work may take before the worktree is
/// reported as unexamined: a client waits for the answer.
const PREVIEW_BUDGET: Duration = Duration::from_secs(20);
/// How long a removal waits for another creation or removal of the worktree.
const LOCK_WAIT: Duration = Duration::from_secs(10);

/// What `--json` looked at, and what it needs to remove the worktree.
struct Examination {
    report: PreviewReport,
    identity: Option<WorktreeIdentity>,
    key: Option<WorktreeKey>,
    work: UnsavedWork,
}

/// Writes the preview (`--dry-run`) or removes the worktree (`--yes`).
pub(super) fn run_worktree_rm_json(
    arguments: &WorktreeRmArguments,
    target: &Target,
    state_directory: &Path,
) -> Result<u8, ToolError> {
    let examination = match examine(target, state_directory) {
        Ok(examination) => examination,
        Err(failure) => return print_failure(&failure),
    };
    if arguments.dry_run {
        write_stdout(&to_line(&examination.report))?;
        return Ok(exit_code::SUCCESS);
    }
    remove(arguments, target, state_directory, examination)
}

fn print_failure(failure: &RemovalFailure) -> Result<u8, ToolError> {
    failure.announce();
    let (line, code) = report_of_failure(failure);
    write_stdout(&line)?;
    Ok(code)
}

fn remove(
    arguments: &WorktreeRmArguments,
    target: &Target,
    state_directory: &Path,
    examination: Examination,
) -> Result<u8, ToolError> {
    let path = PathBuf::from(&examination.report.path);
    if arguments
        .expect
        .as_ref()
        .is_some_and(|expected| *expected != examination.report.digest)
    {
        return refuse_changed(&path);
    }
    if !examination.report.removable {
        return refuse_blockers(&path, examination.report.blockers);
    }
    let (Some(key), Some(identity)) = (examination.key.as_ref(), examination.identity.as_ref())
    else {
        return refuse_changed(&path);
    };
    let lock = WorktreeLock::acquire_within(state_directory, key, LOCK_WAIT, LockPurpose::Remove)?;
    let Some(_lock) = lock else {
        return print_failure(&RemovalFailure::Busy(path));
    };
    let prepared = match prepare_unchanged(target, identity) {
        Ok(prepared) => prepared,
        Err(failure) => return print_failure(&failure),
    };
    let result = remove_from_terminal(&prepared, false, examination.work, state_directory);
    if let Err(failure) = result {
        return print_failure(&failure);
    }
    kept_worktrees::forget(state_directory, key);
    session_leases::clear(state_directory, key);
    eprintln!("ds: removed {}", path.display());
    let is_branch_deleted = examination
        .report
        .branch
        .as_ref()
        .is_some_and(|branch| branch.will_be_deleted);
    write_stdout(&removed_json(&path, is_branch_deleted, Vec::new()))?;
    Ok(exit_code::SUCCESS)
}

fn prepare_unchanged(
    target: &Target,
    identity: &WorktreeIdentity,
) -> Result<PreparedRemoval, RemovalFailure> {
    ensure_unchanged(&target.path, identity)?;
    prepare_checked(target.clone())
}

fn refuse_blockers(path: &Path, blockers: Vec<Blocker>) -> Result<u8, ToolError> {
    for blocker in &blockers {
        eprintln!(
            "ds: {} cannot be removed: {}",
            path.display(),
            blocker.describe()
        );
    }
    write_stdout(&refusal_of_blockers(path, blockers))?;
    Ok(exit_code::ERROR)
}

fn refuse_changed(path: &Path) -> Result<u8, ToolError> {
    eprintln!(
        "ds: error: the worktree {} is not the one that was previewed; nothing was removed",
        path.display()
    );
    write_stdout(&refusal_changed(path))?;
    Ok(exit_code::ERROR)
}

/// Looks at the worktree the way the preview does, and reports what is
/// unknown as a blocker: a count that git could not make, or that ran out of
/// budget, never reads as zero.
fn examine(target: &Target, state_directory: &Path) -> Result<Examination, RemovalFailure> {
    let prepared = match prepare_removal(target.path.clone()) {
        Ok(prepared) => prepared,
        Err(RemovalFailure::NotLinkedWorktree(_)) => {
            return Ok(not_a_worktree(&target.path));
        }
        Err(failure) => return Err(failure),
    };
    if ensure_belongs_to(&prepared, target.repository_main_root.as_deref()).is_err() {
        return Ok(not_a_worktree(&target.path));
    }
    Ok(examine_worktree(&prepared, state_directory))
}

fn not_a_worktree(path: &Path) -> Examination {
    let instance = known_instance(path).map(|found| found.record().name.clone());
    let blockers = vec![Blocker::MainCheckout];
    Examination {
        report: PreviewReport {
            version: REPORT_VERSION,
            path: path.display().to_string(),
            folder: FolderState::Present,
            instance,
            branch: None,
            removable: false,
            blockers,
            digest: digest_of(&DigestInput {
                path,
                identity: "",
                git_folder: "",
                branch: None,
                will_stop: &[],
                shared_databases: &[],
            }),
            will_stop: Vec::new(),
            left_running: Vec::new(),
            deletes_ignored_files: false,
            shared_databases: Vec::new(),
            remains: None,
            empty_folders: None,
            kept: None,
        },
        identity: None,
        key: None,
        work: UnsavedWork {
            uncommitted_changes: 0,
            unreachable_commits: 0,
        },
    }
}

fn examine_worktree(prepared: &PreparedRemoval, state_directory: &Path) -> Examination {
    let removal = &prepared.removal;
    let scope = prepared.scope();
    let key = WorktreeKey::of(&removal.path);
    let identity = identity_of(&removal.path).ok();
    let listing = ensure_listed_and_unlocked(removal);
    let deadline = Deadline::starting_now(PREVIEW_BUDGET);
    let counts = count_unsaved_work_within(removal, Some(deadline)).ok();
    let processes = find_instance_processes(&removal.path, scope.as_ref());
    let in_use = find_foreign_processes(&removal.path, scope.as_ref(), Requester::Terminal);
    let sessions = key.as_ref().map_or_else(Vec::new, |key| {
        live_other_sessions(state_directory, key, &SystemProcesses, Requester::Terminal)
    });
    let records = session_records::live(state_directory, &is_session_alive);
    let blockers = blockers_of(&Findings {
        uncommitted_changes: counts.map(|work| work.uncommitted_changes),
        unreachable_commits: counts.map(|work| work.unreachable_commits),
        sessions: &sessions,
        records: &records,
        in_use: &in_use,
        is_locked: matches!(listing, Err(RemovalFailure::Locked(_))),
        is_main_checkout: matches!(listing, Err(RemovalFailure::NotLinkedWorktree(_))),
        is_unexamined: is_unexamined(&listing) || identity.is_none() || key.is_none(),
    });
    let branch = removal.branch.as_ref().map(|name| BranchReport {
        name: name.clone(),
        will_be_deleted: super::worktree_removal::is_branch_deletable(removal),
    });
    let will_stop: Vec<ReportedProcess> = processes.targets.iter().map(Into::into).collect();
    let left_running: Vec<ReportedProcess> = processes.others.iter().map(Into::into).collect();
    let shared_databases: Vec<SharedDatabase> = Vec::new();
    let identity_text = identity.map_or_default(|identity| identity.to_text());
    let digest = digest_of(&DigestInput {
        path: &removal.path,
        identity: &identity_text,
        git_folder: &git_folder_of(&removal.path),
        branch: branch.as_ref(),
        will_stop: &will_stop,
        shared_databases: &shared_databases,
    });
    let kept = key
        .as_ref()
        .and_then(|key| kept_worktrees::read(state_directory, key));
    let report = PreviewReport {
        version: REPORT_VERSION,
        path: removal.path.display().to_string(),
        folder: FolderState::Present,
        instance: scope.map(|scope| scope.name),
        branch,
        removable: blockers.is_empty(),
        blockers,
        digest,
        will_stop,
        left_running,
        deletes_ignored_files: true,
        shared_databases,
        remains: None,
        empty_folders: None,
        kept: kept.as_ref().map(KeptReport::from),
    };
    Examination {
        report,
        identity,
        key,
        work: counts.unwrap_or(UnsavedWork {
            uncommitted_changes: 0,
            unreachable_commits: 0,
        }),
    }
}

fn is_unexamined(listing: &Result<(), RemovalFailure>) -> bool {
    matches!(
        listing,
        Err(RemovalFailure::Git(_) | RemovalFailure::Checkout(_))
    )
}

/// The content of the `.git` file of the worktree: which git folder it
/// belongs to. A worktree recreated under the same name points to a new one.
fn git_folder_of(path: &Path) -> String {
    std::fs::read_to_string(path.join(".git")).unwrap_or_default()
}
