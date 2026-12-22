//! What a `ds worktree land` remembers until the branch of the worktree is
//! settled on the remote: the commit the base was at before the first attempt,
//! and the commit it landed. A run made after a failed publication finds the
//! base already advanced, and would otherwise keep that branch as not merged.

use std::path::Path;

use crate::checkout::CheckoutError;
use crate::git_worktree::{is_ancestor, read_config, unset_config, write_config};

/// One key for the three values: writing it is then atomic.
const LANDING_NAME: &str = "devslotLanding";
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
    /// Where the remote base was last seen, before anything of the branch
    /// reached it.
    pub remote_base: Option<String>,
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
    let Some(value) = read_config(main_root, &key(branch, LANDING_NAME))? else {
        return Ok(None);
    };
    let mut fields = value.split(' ');
    let (Some(base), Some(commit), Some(landed_onto)) =
        (fields.next(), fields.next(), fields.next())
    else {
        return Ok(None);
    };
    if landed_onto != target {
        return Ok(None);
    }
    let (base, commit) = (base.to_owned(), commit.to_owned());
    let remote_base = fields
        .next()
        .filter(|text| is_commit_id(text))
        .map(str::to_owned);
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
        remote_base,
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
        return unset_config(main_root, &key(branch, LANDING_NAME));
    };
    let remote_base = landing.remote_base.as_deref().unwrap_or_default();
    let value = format!(
        "{} {} {} {remote_base}",
        landing.base, landing.commit, landing.target
    );
    write_config(main_root, (&key(branch, LANDING_NAME), &value), None)
}
