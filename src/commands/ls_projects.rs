//! The `projects` of `ds ls`: the folders found on the machine, with the last
//! landing of each repository.

use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use crate::inventory::{
    CheckoutKind, FoundCheckout, FoundProject, Inventory, InventoryScope, KnownInstance, Repair,
    checkout_id, collect, holds_only_directories,
};
use crate::kept_worktrees::utc_date;
use crate::last_landing::{self, LastLanding};
use crate::registry::record::Registry;
use crate::report::{ListedCheckout, ListedLanding, ListedProject};

/// The projects of the machine, and whether some folders were left unread.
pub fn list_projects(
    registry: &Registry,
    worktrees_root: Option<&Path>,
    state_directory: &Path,
) -> (Vec<ListedProject>, bool) {
    let inventory = inventory_of(registry, worktrees_root);
    let root = worktrees_root.and_then(|root| root.canonicalize().ok());
    let projects = inventory
        .projects
        .into_iter()
        .map(|project| listed_project(project, root.as_deref(), state_directory))
        .collect();
    (projects, inventory.is_partial)
}

/// The folders of the machine, the registered instances included.
pub fn inventory_of(registry: &Registry, worktrees_root: Option<&Path>) -> Inventory {
    let instances: Vec<KnownInstance> = registry
        .instances
        .iter()
        .map(|instance| KnownInstance {
            name: instance.name.clone(),
            path: instance.path.clone(),
            project: instance
                .origin
                .as_ref()
                .map(|origin| origin.project.clone()),
        })
        .collect();
    collect(&InventoryScope {
        worktrees_root,
        instances: &instances,
    })
}

fn listed_project(
    project: FoundProject,
    worktrees_root: Option<&Path>,
    state_directory: &Path,
) -> ListedProject {
    let last_landing = last_landing_of(&project, state_directory).map(listed_landing);
    ListedProject {
        name: project.name,
        path: project.path.display().to_string(),
        state: project.state,
        is_ambiguous: project.is_ambiguous,
        last_landing,
        checkouts: project
            .checkouts
            .into_iter()
            .map(|checkout| listed_checkout(checkout, worktrees_root))
            .collect(),
    }
}

fn listed_checkout(checkout: FoundCheckout, worktrees_root: Option<&Path>) -> ListedCheckout {
    let is_empty = (checkout.kind == CheckoutKind::Leftover).then(|| {
        worktrees_root.is_some_and(|root| {
            checkout.path != root
                && checkout.path.starts_with(root)
                && holds_only_directories(&checkout.path)
        })
    });
    let is_repairable = checkout
        .repair
        .as_ref()
        .map(|repair| *repair == Repair::Safe);
    let record_owner = match checkout.repair {
        Some(Repair::TakesRecordOf(owner)) => Some(owner.display().to_string()),
        Some(Repair::Safe | Repair::Unclear) | None => None,
    };
    ListedCheckout {
        id: checkout_id(&checkout.path),
        kind: checkout.kind,
        path: checkout.path.display().to_string(),
        branch: checkout.branch,
        instance: checkout.instance,
        is_repairable,
        record_owner,
        is_empty,
    }
}

/// The latest among the repository of the project and its clones.
fn last_landing_of(project: &FoundProject, state_directory: &Path) -> Option<LastLanding> {
    let clones = project
        .checkouts
        .iter()
        .filter(|checkout| checkout.kind == CheckoutKind::Clone)
        .map(|checkout| checkout.path.as_path());
    std::iter::once(project.path.as_path())
        .chain(clones)
        .filter_map(|root| last_landing::read(state_directory, root))
        .max_by_key(|landing| landing.landed_at)
}

fn listed_landing(landing: LastLanding) -> ListedLanding {
    ListedLanding {
        date: utc_date(UNIX_EPOCH + Duration::from_secs(landing.landed_at)),
        branch: landing.branch,
        target: landing.target,
        base: landing.base,
        remote_branch: landing.remote_branch,
    }
}
