//! Trying a refused removal again, with every check of the first time.

use std::path::Path;

use crate::commands::worktree_removal::remove_again;
use crate::git_worktree::head_commit;
use crate::kept_worktrees;
use crate::session_leases;
use crate::worktree_lock::WorktreeKey;

/// Removes the worktree of `key`, whose lock the caller holds, when its note
/// still asks for it. A commit made since the refusal gives the retry up: the
/// note stays, and only a new request removes the worktree. A refusal leaves
/// the note as it is.
pub fn retry_removal(key: &WorktreeKey, state_directory: &Path) {
    let Some(kept) = kept_worktrees::read(state_directory, key) else {
        return;
    };
    if !kept.is_awaiting_retry() {
        return;
    }
    let path = key.path();
    let commit = match head_commit(path) {
        Ok(commit) => commit,
        Err(error) => {
            eprintln!("ds: warning: {} was not examined: {error}", path.display());
            return;
        }
    };
    if kept.commit != Some(commit) {
        give_up(key, state_directory);
        return;
    }
    match remove_again(path.to_path_buf(), state_directory) {
        Ok(()) => {
            kept_worktrees::forget(state_directory, key);
            session_leases::clear(state_directory, key);
            eprintln!("ds: removed {}", path.display());
        }
        Err(failure) => {
            eprintln!("ds: {} stays: {failure}", path.display());
            if failure.ends_retries() {
                give_up(key, state_directory);
            }
        }
    }
}

fn give_up(key: &WorktreeKey, state_directory: &Path) {
    if let Err(error) = kept_worktrees::give_up_retry(state_directory, key) {
        eprintln!("ds: warning: could not give up the retry: {error}");
    }
}
