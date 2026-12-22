//! `git merge` replaces ignored files without a word: what the landing would
//! overwrite in the checkout that advances, looked for before it does.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::checkout::CheckoutError;
use crate::git_worktree::{added_paths, is_tracked_file_in_index};

const MAX_LISTED_PATHS: usize = 10;

/// What the paths added between the two `references` would replace in
/// `checkout_root`: they must not exist there.
pub fn untracked_blockers(
    checkout_root: &Path,
    references: (&str, &str),
) -> Result<Vec<PathBuf>, CheckoutError> {
    let added = added_paths(checkout_root, references)?;
    let mut tracked_parents: HashMap<PathBuf, bool> = HashMap::new();
    let mut blockers: Vec<PathBuf> = Vec::new();
    for path in &added {
        let blocker = first_blocker(checkout_root, path, &mut tracked_parents)?;
        if let Some(blocker) = blocker.filter(|blocker| !blockers.contains(blocker)) {
            blockers.push(blocker);
        }
    }
    Ok(blockers)
}

/// What stops `added` from being written in `checkout_root` without losing
/// something: a parent that exists as a file or a symlink and is not a
/// tracked file of the checkout's index (git replaces a tracked one, and
/// refuses when it is modified), or the path itself when anything is there.
/// `tracked_parents` remembers the answer of git per parent.
fn first_blocker(
    checkout_root: &Path,
    added: &Path,
    tracked_parents: &mut HashMap<PathBuf, bool>,
) -> Result<Option<PathBuf>, CheckoutError> {
    if let Some(parent) = blocking_parent(checkout_root, added) {
        if is_tracked_file(checkout_root, parent, tracked_parents)? {
            return Ok(None);
        }
        return Ok(Some(parent.to_path_buf()));
    }
    let exists = std::fs::symlink_metadata(checkout_root.join(added)).is_ok();
    Ok(exists.then(|| added.to_path_buf()))
}

fn blocking_parent<'a>(checkout_root: &Path, added: &'a Path) -> Option<&'a Path> {
    let mut ancestors: Vec<&Path> = added
        .ancestors()
        .skip(1)
        .filter(|ancestor| !ancestor.as_os_str().is_empty())
        .collect();
    ancestors.reverse();
    ancestors.into_iter().find(|ancestor| {
        std::fs::symlink_metadata(checkout_root.join(ancestor))
            .is_ok_and(|metadata| !metadata.is_dir())
    })
}

fn is_tracked_file(
    checkout_root: &Path,
    parent: &Path,
    tracked_parents: &mut HashMap<PathBuf, bool>,
) -> Result<bool, CheckoutError> {
    if let Some(is_tracked) = tracked_parents.get(parent) {
        return Ok(*is_tracked);
    }
    let is_tracked = is_tracked_file_in_index(checkout_root, parent)?;
    tracked_parents.insert(parent.to_path_buf(), is_tracked);
    Ok(is_tracked)
}

/// The paths as a sentence, cut after a few.
pub fn list_paths(paths: &[PathBuf]) -> String {
    let listed: Vec<String> = paths
        .iter()
        .take(MAX_LISTED_PATHS)
        .map(|path| path.display().to_string())
        .collect();
    let hidden = paths.len().saturating_sub(MAX_LISTED_PATHS);
    if hidden == 0 {
        return listed.join(", ");
    }
    format!("{} and {hidden} more", listed.join(", "))
}
