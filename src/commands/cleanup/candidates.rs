//! What the cleanup has to do, found without running git.

use std::path::{Path, PathBuf};

use crate::app_unit::{UnitManager, unit_name};
use crate::commands::gone_instance::is_gone;
use crate::compose::runner::ContainerListing;
use crate::kept_worktrees::KeptWorktree;
use crate::registry::record::{InstanceRecord, Registry};
use crate::worktree_lock::WorktreeKey;

const GIT_ENTRY: &str = ".git";

/// What is known of the machine without asking more than the listing does.
pub struct Observed<'a> {
    pub registry: &'a Registry,
    pub kept: &'a [KeptWorktree],
    pub listing: Option<&'a ContainerListing>,
    pub units: &'a dyn UnitManager,
}

/// One case to handle.
#[derive(Debug, PartialEq, Eq)]
pub enum Candidate {
    /// A refused removal that may be tried again.
    Retry(PathBuf),
    /// An instance whose worktree is gone and which still runs.
    Stop(Box<InstanceRecord>),
}

impl Candidate {
    /// The key of the worktree of the case.
    pub fn key(&self) -> WorktreeKey {
        match self {
            Self::Retry(path) => WorktreeKey::of_registered(path),
            Self::Stop(instance) => WorktreeKey::of_registered(&instance.path),
        }
    }
}

pub fn find(observed: &Observed) -> Vec<Candidate> {
    let retries = observed
        .kept
        .iter()
        .filter(|kept| kept.is_awaiting_retry())
        .map(|kept| Candidate::Retry(kept.path.clone()));
    let stops = observed
        .registry
        .instances
        .iter()
        .filter(|instance| has_lost_its_worktree(instance) && is_running(observed, &instance.name))
        .map(|instance| Candidate::Stop(Box::new(instance.clone())));
    retries.chain(stops).collect()
}

/// A linked worktree git cannot find any more: its folder is gone, or the
/// `.git` of its folder is. Never a main checkout, and never when the parent
/// folder is missing too, as with a disk that is not mounted.
pub fn has_lost_its_worktree(instance: &InstanceRecord) -> bool {
    let is_linked_worktree = instance
        .origin
        .as_ref()
        .is_some_and(|origin| origin.is_worktree);
    is_linked_worktree
        && instance.path.parent().is_some_and(Path::is_dir)
        && (is_gone(&instance.path) || is_gone(&instance.path.join(GIT_ENTRY)))
}

fn is_running(observed: &Observed, name: &str) -> bool {
    let has_running_containers = observed.listing.is_some_and(|listing| {
        listing
            .running_services
            .get(name)
            .is_some_and(|services| !services.is_empty())
    });
    has_running_containers
        || observed
            .units
            .state(&unit_name(name))
            .is_ok_and(|state| state.is_running())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::gone_instance::testing::record;
    use crate::registry::record::CheckoutOrigin;

    fn instance_at(path: &Path, is_worktree: bool) -> InstanceRecord {
        InstanceRecord {
            origin: Some(CheckoutOrigin {
                project: "app".to_owned(),
                is_worktree,
            }),
            ..record(path, "app-feat", 20_000)
        }
    }

    #[test]
    fn should_find_the_worktree_lost_when_its_folder_or_its_git_entry_is_gone() {
        let parent = tempfile::tempdir().unwrap();
        let without_git = parent.path().join("without-git");
        std::fs::create_dir(&without_git).unwrap();

        assert!(has_lost_its_worktree(&instance_at(
            &parent.path().join("gone"),
            true
        )));
        assert!(has_lost_its_worktree(&instance_at(&without_git, true)));
    }

    #[test]
    fn should_keep_a_main_checkout_a_live_worktree_and_an_absent_disk() {
        let parent = tempfile::tempdir().unwrap();
        let live = parent.path().join("live");
        std::fs::create_dir(&live).unwrap();
        std::fs::write(live.join(".git"), "gitdir: x").unwrap();

        assert!(!has_lost_its_worktree(&instance_at(&live, true)));
        assert!(!has_lost_its_worktree(&instance_at(
            &parent.path().join("gone"),
            false
        )));
        assert!(!has_lost_its_worktree(&instance_at(
            &parent.path().join("unmounted/feat"),
            true
        )));
    }
}
