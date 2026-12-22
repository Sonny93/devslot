//! `ds hook worktree-remove`: removes the git worktree of a Claude Code
//! session, stops the processes of its instance, deletes its data, forgets its
//! instance, then deletes the branch when it is merged (see
//! `commands::worktree_removal` for the order). A worktree that holds unsaved
//! work (uncommitted changes, commits found nowhere else) is kept, whatever
//! the user answered to Claude Code: only `ds worktree rm` from a terminal
//! deletes it. Exit 0 means the folder is
//! gone; any other exit tells Claude Code the removal failed and the worktree
//! stays, which is also what happens when another session or program still
//! runs in the worktree. The closing session is recognised through the
//! `CLAUDE_PID` variable Claude Code sets for its hooks. A kept worktree is
//! noted with the commit it is on, so that the automatic cleanup can try the
//! removal again once what refused it is gone.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Deserialize;

use super::failure::HookFailure;
use super::input::read_input;
use crate::checkout::CheckoutError;
use crate::cli::exit_code;
use crate::commands::worktree_removal::{BUSY_REASON, remove_linked_worktree};
use crate::error::ToolError;
use crate::git_worktree::head_commit;
use crate::instance_processes::claude_pid_from_environment;
use crate::kept_worktrees::{self, KeptCode};
use crate::paths::DevslotPaths;
use crate::session_leases;
use crate::worktree_lock::{LockPurpose, WorktreeKey, WorktreeLock};

#[derive(Debug, Deserialize)]
struct WorktreeRemoveInput {
    worktree_path: PathBuf,
}

/// Reads the hook input from stdin and removes the worktree, unless another
/// creation or removal of it holds its lock: then the worktree is kept, noted
/// for `ds ls`, and the hook still exits 0 (the other holder decides).
pub fn run_worktree_remove() -> Result<u8, HookFailure> {
    let input: WorktreeRemoveInput = read_input(std::io::stdin())?;
    let paths = DevslotPaths::from_process().map_err(ToolError::from)?;
    let state_directory = paths.state_directory();
    let Some(key) = WorktreeKey::of(&input.worktree_path) else {
        return Ok(exit_code::SUCCESS);
    };
    let Some(_lock) = WorktreeLock::try_acquire(state_directory, &key, LockPurpose::Remove)? else {
        note_busy(state_directory, &key);
        return Ok(exit_code::SUCCESS);
    };
    remove_locked(&input.worktree_path, state_directory, &key)
}

fn remove_locked(
    worktree_path: &Path,
    state_directory: &Path,
    key: &WorktreeKey,
) -> Result<u8, HookFailure> {
    let path = match worktree_path.canonicalize() {
        Ok(path) => path,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(exit_code::SUCCESS),
        Err(source) => {
            return Err(CheckoutError::Resolve {
                path: worktree_path.to_path_buf(),
                source,
            }
            .into());
        }
    };
    match remove_linked_worktree(path, claude_pid_from_environment(), state_directory) {
        Ok(()) => {
            kept_worktrees::forget(state_directory, key);
            session_leases::clear(state_directory, key);
            Ok(exit_code::SUCCESS)
        }
        Err(failure) => {
            keep_noted(
                state_directory,
                key,
                (failure.kept_code(), &failure.kept_reason()),
                worktree_path,
            );
            failure.announce();
            Ok(failure.exit_code())
        }
    }
}

/// The holder of the lock may be the retry of an earlier request, which reads
/// the note again before deleting: a note awaiting that retry is left as is.
fn note_busy(state_directory: &Path, key: &WorktreeKey) {
    let is_awaiting_retry =
        kept_worktrees::read(state_directory, key).is_some_and(|kept| kept.is_awaiting_retry());
    if !is_awaiting_retry {
        keep_noted(
            state_directory,
            key,
            (KeptCode::Busy, BUSY_REASON),
            key.path(),
        );
    }
}

/// Notes that the worktree was kept, with the commit it is on: the removal was
/// asked for, so it may be tried again once what refused it is gone.
fn keep_noted(
    state_directory: &Path,
    key: &WorktreeKey,
    why: (KeptCode, &str),
    worktree_path: &Path,
) {
    let commit = head_commit(worktree_path).ok();
    let recorded = kept_worktrees::record_awaiting_retry(
        state_directory,
        key,
        why,
        SystemTime::now(),
        commit.as_deref(),
    );
    let Err(error) = recorded else {
        return;
    };
    if error.kind() != ErrorKind::NotFound {
        eprintln!(
            "ds: warning: could not note that {} was kept: {error}",
            key.path().display()
        );
    }
}
