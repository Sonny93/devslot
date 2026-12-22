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
    retries.chain(running_lost_instances(observed)).collect()
}

/// The instances without their worktree which still run. systemd is asked about
/// all those without a container at once: `ds ls` comes here every few seconds.
fn running_lost_instances(observed: &Observed) -> Vec<Candidate> {
    let (with_containers, without_containers): (Vec<_>, Vec<_>) = observed
        .registry
        .instances
        .iter()
        .filter(|instance| has_lost_its_worktree(instance))
        .partition(|instance| has_running_containers(observed, &instance.name));
    let units: Vec<String> = without_containers
        .iter()
        .map(|instance| unit_name(&instance.name))
        .collect();
    let details = observed.units.details(&units).unwrap_or_default();
    let with_running_app = without_containers
        .into_iter()
        .zip(details)
        .filter(|(_, details)| details.state.is_running())
        .map(|(instance, _)| instance);
    with_containers
        .into_iter()
        .chain(with_running_app)
        .map(|instance| Candidate::Stop(Box::new(instance.clone())))
        .collect()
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

fn has_running_containers(observed: &Observed, name: &str) -> bool {
    observed.listing.is_some_and(|listing| {
        listing
            .running_services
            .get(name)
            .is_some_and(|services| !services.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_unit::testing::FakeUnits;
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
    fn should_ask_systemd_once_about_every_lost_instance_and_stop_the_running_one() {
        let parent = tempfile::tempdir().unwrap();
        let up = InstanceRecord {
            name: "app-up".to_owned(),
            ..instance_at(&parent.path().join("up"), true)
        };
        let down = InstanceRecord {
            name: "app-down".to_owned(),
            ..instance_at(&parent.path().join("down"), true)
        };
        let registry = Registry {
            instances: vec![up.clone(), down],
            ..Registry::default()
        };
        let units = FakeUnits::default().with_running(&unit_name("app-up"));

        let candidates = find(&Observed {
            registry: &registry,
            kept: &[],
            listing: None,
            units: &units,
        });

        assert_eq!(candidates, [Candidate::Stop(Box::new(up))]);
        assert_eq!(
            units.calls(),
            [format!(
                "details {} {}",
                unit_name("app-up"),
                unit_name("app-down")
            )]
        );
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
