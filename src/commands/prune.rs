//! `ds prune`: forget the instances whose folder no longer exists, after
//! stopping their app and deleting their containers and volumes, and the
//! opted-out paths whose folder is gone too. App units that no registry entry
//! owns are stopped as well.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::app_unit::{SYSTEM_CGROUP_ROOT, SystemdUserManager, UnitManager, stop_app, unit_name};
use crate::cli::confirm::{ConfirmationPolicy, exit_code_unless_confirmed};
use crate::cli::exit_code;
use crate::commands::gone_instance::{
    forget_instance_state, is_gone, launched_processes, processes_in_folder,
    stop_launched_processes,
};
use crate::commands::machine::Machine;
use crate::commands::registering::LOCK_TIMEOUT;
use crate::commands::shared_step::release_shared;
use crate::compose::runner::{ComposeRunner, DockerRunner, delete_project_data};
use crate::ensure_cache::sweep_stale;
use crate::error::ToolError;
use crate::instance_processes::{
    ProcessControl, SystemProcesses, is_session_alive, join_summaries,
};
use crate::registry::record::{InstanceRecord, Registry, RegistryChange};
use crate::registry::store::RegistryStore;
use crate::session_leases;

const COMMAND_NAME: &str = "ds prune";

/// What the cleanup of the gone instances gave.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Cleanup {
    /// The paths whose containers and volumes are deleted.
    pub cleaned: Vec<PathBuf>,
    /// How many instances could not be cleaned.
    pub failures: usize,
}

/// Deletes the data of the instances whose folder is gone and forgets them.
pub fn run_prune(policy: ConfirmationPolicy) -> Result<u8, ToolError> {
    let machine = Machine::from_process()?;
    sweep_stale(machine.paths.state_directory(), SystemTime::now());
    session_leases::sweep_dead(machine.paths.state_directory(), &is_session_alive);
    let units = SystemdUserManager::new();
    let listed_units = listed_app_units(&units);
    let registry = machine.store.read()?;
    let orphan_units = if machine.paths.registry_file.is_file() {
        orphan_units_of(listed_units, &registry)
    } else {
        Vec::new()
    };
    let gone_instances: Vec<InstanceRecord> = registry
        .instances
        .iter()
        .filter(|instance| is_gone(&instance.path))
        .cloned()
        .collect();
    let gone_paths: Vec<&PathBuf> = registry
        .opted_out
        .iter()
        .filter(|path| is_gone(path))
        .collect();
    if gone_instances.is_empty() && gone_paths.is_empty() && orphan_units.is_empty() {
        eprintln!("ds: nothing to prune");
        return Ok(exit_code::SUCCESS);
    }
    list_gone(&gone_instances, &gone_paths, &orphan_units);
    if let Some(code) = refuse_unless_confirmed(&gone_instances, &orphan_units, policy) {
        return Ok(code);
    }
    let runner = DockerRunner::from_environment();
    let cleanup = clean_instances(
        &runner,
        &units,
        &SystemProcesses,
        Path::new(SYSTEM_CGROUP_ROOT),
        &gone_instances,
        &|instance| {
            machine
                .store
                .read()
                .is_ok_and(|registry| is_still_prunable(&registry, instance))
        },
    );
    let cleanup = release_shared_data(&machine, cleanup, &gone_instances);
    let still_orphans = machine
        .store
        .read()
        .map_or_default(|registry| orphan_units_of(orphan_units, &registry));
    let orphan_failures = stop_orphan_units(&units, &still_orphans);
    let forgotten = forget(&machine.store, &cleanup.cleaned)?;
    for instance in gone_instances
        .iter()
        .filter(|instance| forgotten.contains(&instance.path))
    {
        forget_instance_state(machine.paths.state_directory(), instance);
    }
    Ok(if cleanup.failures + orphan_failures == 0 {
        exit_code::SUCCESS
    } else {
        exit_code::ERROR
    })
}

fn list_gone(instances: &[InstanceRecord], opted_out: &[&PathBuf], orphan_units: &[String]) {
    if !instances.is_empty() || !opted_out.is_empty() {
        eprintln!("ds: these checkouts no longer exist:");
    }
    for instance in instances {
        eprintln!("  {}  {}", instance.name, instance.path.display());
        let launched = launched_processes(&SystemProcesses, &instance.name);
        if !launched.is_empty() {
            eprintln!("    processes to stop: {}", join_summaries(&launched));
        }
    }
    for path in opted_out {
        eprintln!("  (opted out)  {}", path.display());
    }
    if !orphan_units.is_empty() {
        eprintln!("ds: these apps belong to no instance:");
    }
    for unit in orphan_units {
        eprintln!("  {unit}");
    }
}

/// The app units the user manager holds; none when it cannot be reached.
/// Listed before the registry is read: a `ds up` registers its instance
/// before it starts the unit, so a unit listed here has its entry in the
/// registry read next, unless it is an orphan.
fn listed_app_units(units: &dyn UnitManager) -> Vec<String> {
    if !units.is_reachable() {
        return Vec::new();
    }
    units.app_units().unwrap_or_default()
}

/// The units of `listed` that no instance of `registry` owns.
pub fn orphan_units_of(listed: Vec<String>, registry: &Registry) -> Vec<String> {
    let owned: Vec<String> = registry
        .instances
        .iter()
        .map(|instance| unit_name(&instance.name))
        .collect();
    listed
        .into_iter()
        .filter(|unit| !owned.contains(unit))
        .collect()
}

/// Stops the units no instance owns; how many could not be stopped.
pub fn stop_orphan_units(units: &dyn UnitManager, orphans: &[String]) -> usize {
    let mut failures = 0;
    for unit in orphans {
        match units.stop(unit) {
            Ok(()) => eprintln!("ds: stopped {unit}: no instance owns it"),
            Err(error) => {
                eprintln!("ds: warning: could not stop {unit} ({error})");
                failures += 1;
            }
        }
    }
    failures
}

fn refuse_unless_confirmed(
    instances: &[InstanceRecord],
    orphan_units: &[String],
    policy: ConfirmationPolicy,
) -> Option<u8> {
    if instances.is_empty() && orphan_units.is_empty() {
        return None;
    }
    let prompt = format!(
        "Stop the processes and delete the containers and volumes of {} instances, forget them and stop {} apps no instance owns? [y/N] ",
        instances.len(),
        orphan_units.len()
    );
    exit_code_unless_confirmed(COMMAND_NAME, policy, &prompt)
}

/// Whether the registry still holds `instance` under the same name and its
/// folder is still gone: a worktree recreated at the same path while the
/// prompt waited must keep its data.
pub fn is_still_prunable(registry: &Registry, instance: &InstanceRecord) -> bool {
    is_gone(&instance.path)
        && registry
            .find(&instance.path)
            .is_some_and(|current| current.name == instance.name)
}

/// Stops the app and what devslot launched, then deletes the containers, volumes and networks of each
/// instance by label, under the name the registry holds. Right before each
/// one, `is_prunable` must still say yes; otherwise it is skipped. An
/// instance whose app or processes cannot be stopped or whose data cannot be deleted stays
/// out of `cleaned`.
pub fn clean_instances(
    runner: &dyn ComposeRunner,
    units: &dyn UnitManager,
    processes: &dyn ProcessControl,
    cgroup_root: &Path,
    instances: &[InstanceRecord],
    is_prunable: &dyn Fn(&InstanceRecord) -> bool,
) -> Cleanup {
    let mut cleanup = Cleanup::default();
    for instance in instances {
        if !is_prunable(instance) {
            eprintln!(
                "ds: skipping {}: its folder is back or its registry entry changed",
                instance.name
            );
            continue;
        }
        if let Err(error) = stop_app(units, cgroup_root, &instance.name) {
            eprintln!(
                "ds: warning: could not stop the app of {} ({error}); it stays in the registry",
                instance.name
            );
            cleanup.failures += 1;
            continue;
        }
        let in_folder = processes_in_folder(processes, instance);
        if !in_folder.is_empty() {
            eprintln!(
                "ds: warning: {} still runs in the folder of {}; it stays in the registry",
                join_summaries(&in_folder),
                instance.name
            );
            cleanup.failures += 1;
            continue;
        }
        if let Err(error) = stop_launched_processes(processes, &instance.name) {
            eprintln!(
                "ds: warning: {}: {error}; it stays in the registry",
                instance.name
            );
            cleanup.failures += 1;
            continue;
        }
        match delete_project_data(runner, &instance.name) {
            Ok(()) => cleanup.cleaned.push(instance.path.clone()),
            Err(error) => {
                eprintln!(
                    "ds: warning: could not delete the containers and volumes of {} ({error}); it stays in the registry",
                    instance.name
                );
                cleanup.failures += 1;
            }
        }
    }
    cleanup
}

/// Drops the databases of the cleaned instances on the shared servers; an
/// instance whose database could not be dropped stays in the registry.
fn release_shared_data(
    machine: &Machine,
    mut cleanup: Cleanup,
    instances: &[InstanceRecord],
) -> Cleanup {
    let cleaned = cleanup.cleaned.clone();
    for instance in instances
        .iter()
        .filter(|instance| cleaned.contains(&instance.path))
    {
        if let Err(error) = release_shared(machine, instance, None) {
            eprintln!(
                "ds: warning: could not drop the database of {} on a shared server ({error}); it stays in the registry",
                instance.name
            );
            cleanup.cleaned.retain(|path| path != &instance.path);
            cleanup.failures += 1;
        }
    }
    cleanup
}

/// In one lock hold: forgets the cleaned instances that are still gone and the
/// opted-out paths that are gone. Returns the paths of the instances forgotten.
pub fn forget(store: &RegistryStore, cleaned: &[PathBuf]) -> Result<Vec<PathBuf>, ToolError> {
    store.locked(LOCK_TIMEOUT, |locked| {
        let removed: Vec<PathBuf> = cleaned
            .iter()
            .filter(|path| is_gone(path))
            .cloned()
            .collect();
        let forgotten: Vec<PathBuf> = locked
            .registry()
            .opted_out
            .iter()
            .filter(|path| is_gone(path))
            .cloned()
            .collect();
        let changes: Vec<RegistryChange> = removed
            .iter()
            .cloned()
            .map(RegistryChange::RemoveInstance)
            .chain(forgotten.iter().cloned().map(RegistryChange::ForgetOptOut))
            .collect();
        locked.apply(&changes)?;
        for path in removed.iter().chain(&forgotten) {
            eprintln!("ds: forgot {}", path.display());
        }
        Ok(removed)
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::app_unit::testing::FakeUnits;
    use crate::commands::gone_instance::testing::FakeLaunched;
    use crate::compose::runner::testing::FakeComposeRunner;
    use crate::discovery::PortKind;
    use crate::paths::{DevslotPaths, PathVariables};
    use crate::port_range::PortRange;
    use crate::registry::record::{AssignedPort, PortDetail};

    const NO_CGROUPS: &str = "/nonexistent/cgroup";

    fn record(path: &Path, name: &str, first: u16) -> InstanceRecord {
        InstanceRecord {
            path: path.to_path_buf(),
            name: name.to_owned(),
            slot: 1,
            range: PortRange {
                first,
                last: first + 49,
            },
            ports: vec![AssignedPort {
                variable: "PORT".to_owned(),
                port: first,
                detail: PortDetail {
                    kind: PortKind::Web,
                    service: None,
                    target: None,
                    default: None,
                },
            }],
            host: format!("{name}.localhost"),
            web_port_variable: None,
            origin: None,
            services: None,
            shared: Vec::new(),
            is_host_unsaved: false,
            note: crate::worktree_note::WorktreeNote::default(),
        }
    }

    fn store_in(directory: &Path) -> RegistryStore {
        RegistryStore::new(
            DevslotPaths::from_variables(&PathVariables {
                config_home: Some(OsString::from(directory.join("config"))),
                state_home: Some(OsString::from(directory.join("state"))),
                home: None,
            })
            .unwrap(),
        )
    }

    #[test]
    fn should_clean_each_instance_by_the_project_label_of_its_registry_name() {
        let runner = FakeComposeRunner::default();
        let instances = [record(Path::new("/gone/a"), "a-1", 20050)];

        let cleanup = clean_instances(
            &runner,
            &FakeUnits::default(),
            &FakeLaunched::default(),
            Path::new(NO_CGROUPS),
            &instances,
            &|_| true,
        );

        let calls = runner.calls();
        assert_eq!(cleanup.cleaned, vec![PathBuf::from("/gone/a")]);
        assert_eq!(
            (calls[0].command, calls[0].project.as_str()),
            ("docker ps", "a-1")
        );
        assert_eq!(calls[0].files, Vec::<PathBuf>::new());
    }

    #[test]
    fn should_keep_the_instance_whose_launched_process_survives() {
        let runner = FakeComposeRunner::default();
        let instances = [record(Path::new("/gone/a"), "a-1", 20050)];

        let cleanup = clean_instances(
            &runner,
            &FakeUnits::default(),
            &FakeLaunched::surviving("a-1", 4100),
            Path::new(NO_CGROUPS),
            &instances,
            &|_| true,
        );

        assert_eq!(cleanup.failures, 1);
        assert_eq!(runner.calls().len(), 0);
    }

    #[test]
    fn should_keep_the_instance_and_count_a_failure_when_the_cleanup_fails() {
        let runner = FakeComposeRunner::default().with_failing_commands(vec!["docker ps"]);
        let instances = [record(Path::new("/gone/a"), "a-1", 20050)];

        let cleanup = clean_instances(
            &runner,
            &FakeUnits::default(),
            &FakeLaunched::default(),
            Path::new(NO_CGROUPS),
            &instances,
            &|_| true,
        );

        assert_eq!(
            cleanup,
            Cleanup {
                cleaned: vec![],
                failures: 1
            }
        );
    }

    #[test]
    fn should_skip_an_instance_that_is_no_longer_prunable_and_delete_nothing() {
        let runner = FakeComposeRunner::default();
        let instances = [record(Path::new("/gone/a"), "a-1", 20050)];

        let cleanup = clean_instances(
            &runner,
            &FakeUnits::default(),
            &FakeLaunched::default(),
            Path::new(NO_CGROUPS),
            &instances,
            &|_| false,
        );

        assert_eq!(cleanup, Cleanup::default());
        assert_eq!(runner.calls(), vec![]);
    }

    #[test]
    fn should_stop_the_app_of_a_gone_instance_and_leave_the_app_of_another_one() {
        let runner = FakeComposeRunner::default();
        let units = FakeUnits::default()
            .with_running(&unit_name("a-1"))
            .with_running(&unit_name("b-1"));
        let instances = [record(Path::new("/gone/a"), "a-1", 20050)];

        let cleanup = clean_instances(
            &runner,
            &units,
            &FakeLaunched::default(),
            Path::new(NO_CGROUPS),
            &instances,
            &|_| true,
        );

        assert_eq!(cleanup.cleaned, vec![PathBuf::from("/gone/a")]);
        assert!(!units.holds(&unit_name("a-1")));
        assert!(units.holds(&unit_name("b-1")));
    }

    #[test]
    fn should_keep_the_instance_and_delete_nothing_when_its_app_cannot_be_stopped() {
        let runner = FakeComposeRunner::default();
        let units = FakeUnits::default()
            .with_running(&unit_name("a-1"))
            .with_failing_stop();
        let instances = [record(Path::new("/gone/a"), "a-1", 20050)];

        let cleanup = clean_instances(
            &runner,
            &units,
            &FakeLaunched::default(),
            Path::new(NO_CGROUPS),
            &instances,
            &|_| true,
        );

        assert_eq!(
            cleanup,
            Cleanup {
                cleaned: vec![],
                failures: 1
            }
        );
        assert_eq!(runner.calls(), vec![]);
    }

    #[test]
    fn should_not_stop_the_app_of_an_instance_that_is_no_longer_prunable() {
        let runner = FakeComposeRunner::default();
        let units = FakeUnits::default().with_running(&unit_name("a-1"));
        let instances = [record(Path::new("/gone/a"), "a-1", 20050)];

        clean_instances(
            &runner,
            &units,
            &FakeLaunched::default(),
            Path::new(NO_CGROUPS),
            &instances,
            &|_| false,
        );

        assert!(units.holds(&unit_name("a-1")));
    }

    #[test]
    fn should_find_the_app_units_that_no_registry_entry_owns() {
        let registry = Registry {
            instances: vec![record(Path::new("/work/a"), "a-1", 20050)],
            opted_out: vec![],
            shared_servers: Vec::new(),
        };
        let listed = vec![unit_name("a-1"), unit_name("orphan-9")];

        assert_eq!(
            orphan_units_of(listed, &registry),
            vec![unit_name("orphan-9")]
        );
    }

    #[test]
    fn should_stop_an_orphan_unit_and_leave_the_unit_of_a_registered_instance() {
        let units = FakeUnits::default()
            .with_running(&unit_name("a-1"))
            .with_running(&unit_name("orphan-9"));

        let failures = stop_orphan_units(&units, &[unit_name("orphan-9")]);

        assert_eq!(failures, 0);
        assert!(units.holds(&unit_name("a-1")));
        assert!(!units.holds(&unit_name("orphan-9")));
    }

    #[test]
    fn should_count_an_orphan_unit_that_cannot_be_stopped_as_a_failure() {
        let units = FakeUnits::default()
            .with_running(&unit_name("orphan-9"))
            .with_failing_stop();

        assert_eq!(stop_orphan_units(&units, &[unit_name("orphan-9")]), 1);
    }

    #[test]
    fn should_not_prune_when_the_folder_came_back_or_the_name_changed() {
        let directory = tempfile::tempdir().unwrap();
        let gone = directory.path().join("gone");
        let registry = Registry {
            instances: vec![record(&gone, "a-1", 20050)],
            opted_out: vec![],
            shared_servers: Vec::new(),
        };

        assert!(is_still_prunable(&registry, &record(&gone, "a-1", 20050)));
        assert!(!is_still_prunable(
            &registry,
            &record(&gone, "other-1", 20050)
        ));
        std::fs::create_dir(&gone).unwrap();
        assert!(!is_still_prunable(&registry, &record(&gone, "a-1", 20050)));
    }

    #[test]
    fn should_forget_only_the_cleaned_instance_and_leave_the_other_entry_untouched() {
        let directory = tempfile::tempdir().unwrap();
        let store = store_in(directory.path());
        let alive = directory.path().to_path_buf();
        let gone_cleaned = directory.path().join("gone-cleaned");
        let gone_kept = directory.path().join("gone-kept");
        store
            .locked(LOCK_TIMEOUT, |locked| {
                locked.save_instance(&record(&alive, "alive-1", 20050))?;
                locked.save_instance(&record(&gone_cleaned, "cleaned-1", 20100))?;
                locked.save_instance(&record(&gone_kept, "kept-1", 20150))
            })
            .unwrap();

        forget(&store, std::slice::from_ref(&gone_cleaned)).unwrap();

        let registry = store.read().unwrap();
        assert!(registry.find(&alive).is_some());
        assert!(registry.find(&gone_cleaned).is_none());
        assert!(registry.find(&gone_kept).is_some());
    }

    #[test]
    fn should_keep_an_instance_whose_folder_came_back_before_the_forgetting() {
        let directory = tempfile::tempdir().unwrap();
        let store = store_in(directory.path());
        let back = directory.path().join("back");
        std::fs::create_dir(&back).unwrap();
        store
            .locked(LOCK_TIMEOUT, |locked| {
                locked.save_instance(&record(&back, "back-1", 20050))
            })
            .unwrap();

        forget(&store, std::slice::from_ref(&back)).unwrap();

        assert!(store.read().unwrap().find(&back).is_some());
    }

    #[test]
    fn should_forget_the_opted_out_paths_whose_folder_is_gone_only() {
        let directory = tempfile::tempdir().unwrap();
        let store = store_in(directory.path());
        let alive = directory.path().to_path_buf();
        let gone = directory.path().join("gone");
        store
            .locked(LOCK_TIMEOUT, |locked| {
                locked.apply(&[
                    RegistryChange::OptOut(alive.clone()),
                    RegistryChange::OptOut(gone.clone()),
                ])
            })
            .unwrap();

        forget(&store, &[]).unwrap();

        let registry = store.read().unwrap();
        assert!(registry.is_opted_out(&alive));
        assert!(!registry.is_opted_out(&gone));
    }
}
