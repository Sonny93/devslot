//! What a `ds worktree land` remembers until the branch of the worktree is
//! settled on the remote: the commit the base was at before the first attempt,
//! and the commit it landed. A run made after a failed publication finds the
//! base already advanced, and would otherwise keep that branch as not merged.

use std::path::Path;

use crate::checkout::CheckoutError;
use crate::git_worktree::{is_ancestor, read_config, unset_config, write_config};

const BASE_NAME: &str = "devslotLandBase";
const COMMIT_NAME: &str = "devslotLandCommit";
const TARGET_NAME: &str = "devslotLandTarget";
const COMMIT_ID_LENGTHS: [usize; 2] = [40, 64];

/// A landing whose remote branch is not settled yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingLanding {
    /// The commit the base was at before anything of the branch reached it.
    pub base: String,
    /// The commit that was landed.
    pub commit: String,
    /// The branch it was landed onto.
    pub target: String,
}

fn key(branch: &str, name: &str) -> String {
    format!("branch.{branch}.{name}")
}

/// The remembered landing of `branch`, only while the commit it landed is
/// still in both `branch` and `target`: a rebase or a reset makes it stale.
/// A landing onto another target says nothing about this one.
pub fn recall(
    main_root: &Path,
    (branch, target): (&str, &str),
) -> Result<Option<PendingLanding>, CheckoutError> {
    let base = read_config(main_root, &key(branch, BASE_NAME))?;
    let commit = read_config(main_root, &key(branch, COMMIT_NAME))?;
    if read_config(main_root, &key(branch, TARGET_NAME))?.as_deref() != Some(target) {
        return Ok(None);
    }
    let (Some(base), Some(commit)) = (base, commit) else {
        return Ok(None);
    };
    if !is_commit_id(&base) || !is_commit_id(&commit) {
        return Ok(None);
    }
    for holder in [branch, target] {
        let reference = format!("refs/heads/{holder}");
        if !is_ancestor(main_root, &commit, &reference).unwrap_or(false) {
            return Ok(None);
        }
    }
    Ok(Some(PendingLanding {
        base,
        commit,
        target: target.to_owned(),
    }))
}

fn is_commit_id(text: &str) -> bool {
    COMMIT_ID_LENGTHS.contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Writes `landing` for `branch`, or erases what was there with `None`.
pub fn remember(
    main_root: &Path,
    branch: &str,
    landing: Option<&PendingLanding>,
) -> Result<(), CheckoutError> {
    let Some(landing) = landing else {
        unset_config(main_root, &key(branch, BASE_NAME))?;
        unset_config(main_root, &key(branch, COMMIT_NAME))?;
        return unset_config(main_root, &key(branch, TARGET_NAME));
    };
    write_config(
        main_root,
        (&key(branch, TARGET_NAME), &landing.target),
        None,
    )?;
    write_config(main_root, (&key(branch, BASE_NAME), &landing.base), None)?;
    write_config(
        main_root,
        (&key(branch, COMMIT_NAME), &landing.commit),
        None,
    )
}
