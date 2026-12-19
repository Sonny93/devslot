//! What `ds ls` does about a gone instance that left nothing: it forgets it
//! without asking. Anything unknown (Docker or systemd silent, a removal or a
//! creation of that worktree in progress) keeps the entry.

use std::path::Path;
use std::time::Duration;

use super::gone_instance::{
    app_of, forget_instance_state, is_gone, is_unchanged_and_gone, launched_processes,
    processes_in_folder,
};
use crate::app_unit::UnitManager;
use crate::commands::machine::Machine;
use crate::commands::shared_step::has_shared_assignment;
use crate::compose::runner::{ComposeRunner, ContainerListing, delete_project_networks};
use crate::error::ToolError;
use crate::instance_processes::ProcessControl;
use crate::registry::record::{InstanceRecord, Registry, RegistryChange};
use crate::worktree_lock::{LockPurpose, WorktreeKey, WorktreeLock};

/// How long `ds ls` waits for the registry lock: a forgetting can wait for the
/// next listing.
const REGISTRY_WAIT: Duration = Duration::from_secs(1);

/// Forgets the gone instances of `registry` that hold nothing, one line on
/// stderr each. `listing` is `None` when Docker did not answer. Returns
/// whether the registry changed.
pub fn forget_empty_gone_instances(
    machine: &Machine,
    runner: &dyn ComposeRunner,
    units: &dyn UnitManager,
    processes: &dyn ProcessControl,
    listing: Option<&ContainerListing>,
    registry: &Registry,
) -> bool {
    let Some(listing) = listing else {
        return false;
    };
    let candidates: Vec<&InstanceRecord> = registry
        .instances
        .iter()
        .filter(|instance| is_candidate(instance, listing))
        .collect();
    if candidates.is_empty() {
        return false;
    }
    let volume_projects = match runner.volume_projects() {
        Ok(projects) => projects,
        Err(error) => {
            eprintln!("ds: warning: could not tell which gone instances have volumes ({error})");
            return false;
        }
    };
    let mut is_changed = false;
    for instance in candidates {
        if !volume_projects.contains(&instance.name) && is_idle(units, processes, instance) {
            is_changed |= forget_if_free(machine, runner, instance);
        }
    }
    is_changed
}

/// Gone, under a parent folder that still exists (an unmounted disk takes the
/// parent with it), with no container or shared database: what costs no call.
fn is_candidate(instance: &InstanceRecord, listing: &ContainerListing) -> bool {
    is_gone(&instance.path)
        && has_parent(&instance.path)
        && !listing.project_containers.contains_key(&instance.name)
        && !has_shared_assignment(instance)
}

/// No app unit, nothing devslot launched and nothing left in the folder. Asked after the
/// volumes, so that an instance kept for them costs no `systemctl` call and no
/// pass over `/proc` at every listing.
fn is_idle(
    units: &dyn UnitManager,
    processes: &dyn ProcessControl,
    instance: &InstanceRecord,
) -> bool {
    matches!(app_of(units, &instance.name), Ok(None))
        && launched_processes(processes, &instance.name).is_empty()
        && processes_in_folder(processes, instance).is_empty()
}

fn has_parent(path: &Path) -> bool {
    path.parent().is_some_and(Path::is_dir)
}

fn forget_if_free(
    machine: &Machine,
    runner: &dyn ComposeRunner,
    instance: &InstanceRecord,
) -> bool {
    let state_directory = machine.paths.state_directory();
    let key = WorktreeKey::of_registered(&instance.path);
    let lock = WorktreeLock::try_acquire(state_directory, &key, LockPurpose::Remove);
    let _lock = match lock {
        Ok(Some(lock)) => lock,
        Ok(None) => return false,
        Err(error) => return warn_kept(instance, &error),
    };
    if !is_unchanged_and_gone(&machine.store, instance) {
        return false;
    }
    if let Err(error) = delete_project_networks(runner, &instance.name) {
        return warn_kept(instance, &error);
    }
    match forget_unchanged(machine, instance) {
        Ok(true) => {}
        Ok(false) => return false,
        Err(error) => return warn_kept(instance, &error),
    }
    forget_instance_state(state_directory, instance);
    eprintln!(
        "ds: forgot {} ({}): its folder is gone and it held nothing",
        instance.name,
        instance.path.display()
    );
    true
}

/// Removes the entry when it is still the one that was examined and its folder
/// still gone; a concurrent `ds ls` finds nothing left to remove.
fn forget_unchanged(machine: &Machine, instance: &InstanceRecord) -> Result<bool, ToolError> {
    machine.store.locked(REGISTRY_WAIT, |locked| {
        let is_unchanged = is_gone(&instance.path)
            && has_parent(&instance.path)
            && locked.registry().find(&instance.path) == Some(instance);
        if is_unchanged {
            locked.apply(&[RegistryChange::RemoveInstance(instance.path.clone())])?;
        }
        Ok(is_unchanged)
    })
}

fn warn_kept(instance: &InstanceRecord, error: &dyn std::fmt::Display) -> bool {
    eprintln!(
        "ds: warning: could not forget {} ({error}); it stays in the registry",
        instance.name
    );
    false
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::app_unit::testing::FakeUnits;
    use crate::app_unit::unit_name;
    use crate::commands::gone_instance::testing::{FakeLaunched, machine_in, record, saved};
    use crate::compose::runner::testing::FakeComposeRunner;
    use crate::shared::model::{
        Access, DatabaseAccess, ServiceVariables, SharedAssignment, SharedFamily, SharedUse,
    };

    struct Sandbox {
        directory: tempfile::TempDir,
        machine: Machine,
        gone: InstanceRecord,
        neighbour: InstanceRecord,
        launched: FakeLaunched,
    }

    impl Sandbox {
        /// One gone instance and one whose folder exists.
        fn new() -> Self {
            let directory = tempfile::tempdir().unwrap();
            let machine = machine_in(directory.path());
            let gone = record(&directory.path().join("gone"), "a-1", 20050);
            let neighbour = record(directory.path(), "b-1", 20100);
            saved(&machine, &[&gone, &neighbour]);
            Self {
                directory,
                machine,
                gone,
                neighbour,
                launched: FakeLaunched::default(),
            }
        }

        fn forget(
            &self,
            runner: &FakeComposeRunner,
            units: &FakeUnits,
            listing: Option<&ContainerListing>,
        ) -> bool {
            let registry = self.machine.store.read().unwrap();
            forget_empty_gone_instances(
                &self.machine,
                runner,
                units,
                &self.launched,
                listing,
                &registry,
            )
        }

        fn names(&self) -> Vec<String> {
            let registry = self.machine.store.read().unwrap();
            registry
                .instances
                .iter()
                .map(|instance| instance.name.clone())
                .collect()
        }

        fn assert_nothing_forgotten(&self, is_changed: bool) {
            assert!(!is_changed);
            assert_eq!(self.names(), vec!["a-1", "b-1"]);
        }
    }

    fn empty_listing() -> ContainerListing {
        ContainerListing::default()
    }

    #[test]
    fn should_forget_a_gone_instance_that_holds_nothing_and_keep_its_neighbour() {
        let sandbox = Sandbox::new();
        let runner = FakeComposeRunner::default().with_volume_projects(&["b-1"]);

        let is_changed = sandbox.forget(&runner, &FakeUnits::default(), Some(&empty_listing()));

        assert!(is_changed);
        assert_eq!(sandbox.names(), vec![sandbox.neighbour.name.as_str()]);
    }

    #[test]
    fn should_keep_a_gone_instance_that_has_a_volume() {
        let sandbox = Sandbox::new();
        let runner = FakeComposeRunner::default().with_volume_projects(&["a-1"]);

        let is_changed = sandbox.forget(&runner, &FakeUnits::default(), Some(&empty_listing()));

        sandbox.assert_nothing_forgotten(is_changed);
    }

    #[test]
    fn should_keep_a_gone_instance_that_has_a_container() {
        let sandbox = Sandbox::new();
        let mut listing = empty_listing();
        listing
            .project_containers
            .insert(sandbox.gone.name.clone(), vec!["a-1-db-1".to_owned()]);

        let is_changed = sandbox.forget(
            &FakeComposeRunner::default(),
            &FakeUnits::default(),
            Some(&listing),
        );

        sandbox.assert_nothing_forgotten(is_changed);
    }

    #[test]
    fn should_keep_a_gone_instance_whose_app_unit_is_loaded_even_failed() {
        let sandbox = Sandbox::new();
        let units = FakeUnits::default().with_failed(&unit_name("a-1"));

        let is_changed = sandbox.forget(
            &FakeComposeRunner::default(),
            &units,
            Some(&empty_listing()),
        );

        sandbox.assert_nothing_forgotten(is_changed);
    }

    #[test]
    fn should_keep_a_gone_instance_whose_launched_process_still_runs() {
        let mut sandbox = Sandbox::new();
        sandbox.launched = FakeLaunched::running("a-1", 4100);

        let is_changed = sandbox.forget(
            &FakeComposeRunner::default(),
            &FakeUnits::default(),
            Some(&empty_listing()),
        );

        sandbox.assert_nothing_forgotten(is_changed);
    }

    #[test]
    fn should_keep_a_gone_instance_while_a_process_is_left_in_its_folder() {
        let mut sandbox = Sandbox::new();
        sandbox.launched = FakeLaunched::left_in_folder(4200);

        let is_changed = sandbox.forget(
            &FakeComposeRunner::default(),
            &FakeUnits::default(),
            Some(&empty_listing()),
        );

        sandbox.assert_nothing_forgotten(is_changed);
    }

    #[test]
    fn should_forget_nothing_when_systemd_does_not_answer() {
        let sandbox = Sandbox::new();

        let is_changed = sandbox.forget(
            &FakeComposeRunner::default(),
            &FakeUnits::unreachable(),
            Some(&empty_listing()),
        );

        sandbox.assert_nothing_forgotten(is_changed);
    }

    #[test]
    fn should_forget_nothing_when_docker_does_not_list_the_containers() {
        let sandbox = Sandbox::new();

        let is_changed = sandbox.forget(&FakeComposeRunner::default(), &FakeUnits::default(), None);

        sandbox.assert_nothing_forgotten(is_changed);
    }

    #[test]
    fn should_forget_nothing_when_docker_does_not_list_the_volumes() {
        let sandbox = Sandbox::new();
        let runner = FakeComposeRunner::default().with_failing_commands(vec!["volume projects"]);

        let is_changed = sandbox.forget(&runner, &FakeUnits::default(), Some(&empty_listing()));

        sandbox.assert_nothing_forgotten(is_changed);
    }

    #[test]
    fn should_skip_an_instance_whose_worktree_is_being_created_or_removed() {
        let sandbox = Sandbox::new();
        let key = WorktreeKey::of_registered(&sandbox.gone.path);
        let state_directory = sandbox.machine.paths.state_directory();
        let _held = WorktreeLock::try_acquire(state_directory, &key, LockPurpose::Create)
            .unwrap()
            .unwrap();

        let is_changed = sandbox.forget(
            &FakeComposeRunner::default(),
            &FakeUnits::default(),
            Some(&empty_listing()),
        );

        sandbox.assert_nothing_forgotten(is_changed);
    }

    #[test]
    fn should_keep_a_gone_instance_whose_parent_folder_is_missing_too() {
        let sandbox = Sandbox::new();
        let orphan = record(
            &sandbox.directory.path().join("unmounted/worktree"),
            "c-1",
            20150,
        );
        saved(&sandbox.machine, &[&orphan]);
        let runner = FakeComposeRunner::default();

        sandbox.forget(&runner, &FakeUnits::default(), Some(&empty_listing()));

        assert_eq!(sandbox.names(), vec!["b-1", "c-1"]);
    }

    fn shared_database() -> SharedUse {
        SharedUse {
            service: "postgres".to_owned(),
            image: "postgres:18".to_owned(),
            family: SharedFamily::Postgres,
            port_variable: "DB_PORT".to_owned(),
            scale_variable: "POSTGRES_SCALE".to_owned(),
            service_variables: ServiceVariables::Postgres {
                user: "DB_USER".to_owned(),
                password: "DB_PASSWORD".to_owned(),
                database: "DB_NAME".to_owned(),
            },
            is_active: true,
            has_test_database: false,
            assignment: Some(SharedAssignment {
                server: "devslot-postgres-18".to_owned(),
                port: 20001,
                is_created: true,
                access: Access::Database(DatabaseAccess {
                    database: "a_1".to_owned(),
                    role: "ds_a_1".to_owned(),
                    test: None,
                }),
            }),
        }
    }

    #[test]
    fn should_keep_a_gone_instance_that_has_a_shared_database() {
        let sandbox = Sandbox::new();
        let mut with_database = sandbox.gone.clone();
        with_database.shared = vec![shared_database()];
        saved(&sandbox.machine, &[&with_database]);

        let is_changed = sandbox.forget(
            &FakeComposeRunner::default(),
            &FakeUnits::default(),
            Some(&empty_listing()),
        );

        sandbox.assert_nothing_forgotten(is_changed);
    }

    #[test]
    fn should_leave_the_networks_of_a_folder_that_came_back_after_the_examination() {
        let sandbox = Sandbox::new();
        std::fs::create_dir(&sandbox.gone.path).unwrap();
        let runner = FakeComposeRunner::default()
            .with_networks(vec!["a-1_default".to_owned()])
            .with_failing_commands(vec!["network rm"]);

        let is_changed = forget_if_free(&sandbox.machine, &runner, &sandbox.gone);

        sandbox.assert_nothing_forgotten(is_changed);
        assert_eq!(runner.calls().len(), 0);
    }

    #[test]
    fn should_keep_the_entry_when_its_networks_cannot_be_removed() {
        let sandbox = Sandbox::new();
        let runner = FakeComposeRunner::default()
            .with_networks(vec!["a-1_default".to_owned()])
            .with_failing_commands(vec!["network rm"]);

        let is_changed = sandbox.forget(&runner, &FakeUnits::default(), Some(&empty_listing()));

        sandbox.assert_nothing_forgotten(is_changed);
    }
}
