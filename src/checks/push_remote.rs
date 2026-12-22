//! Several remotes and none chosen: `ds worktree land` would push nothing.

use std::path::Path;

use super::finding::{Check, Finding, Level};
use super::setup::listed;
use crate::git_remote::{PushDestination, list_remotes, resolve_push_destination};
use crate::git_worktree::current_branch;
use crate::project_config::ProjectConfig;

/// The `push_remote_ambiguous` finding, read in the main checkout as
/// `ds worktree land` does. Silent when git cannot tell.
pub fn check_push_remote(main_root: &Path) -> Option<Finding> {
    let is_push_disabled = ProjectConfig::load(main_root).ok()?.land_push == Some(false);
    if is_push_disabled {
        return None;
    }
    let base = current_branch(main_root).ok()??;
    if resolve_push_destination(main_root, &base).ok()? != PushDestination::Ambiguous {
        return None;
    }
    let remotes = list_remotes(main_root).ok()?;
    let names: Vec<&str> = remotes.iter().map(String::as_str).collect();
    Some(Finding::new(
        Level::Warning,
        Check::PushRemoteAmbiguous,
        format!(
            "several remotes ({}) and none is chosen to push {}, so ds worktree land would push nothing; ask the user which one, then run git config remote.pushDefault <name>",
            listed(&names),
            listed(&[base.as_str()])
        ),
    ))
}
