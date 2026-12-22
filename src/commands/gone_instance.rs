//! An instance whose folder is gone: how to tell, what it left behind, and how
//! to delete it. Everything is found by the registry name and the compose
//! project label: the folder is never read.

use std::fmt;
use std::io::ErrorKind;
use std::path::Path;

use serde::Serialize;
use thiserror::Error;

use crate::app_unit::{
    ActiveState, AppStopError, SYSTEM_CGROUP_ROOT, UnitError, UnitManager, forget_fingerprint,
    stop_app, unit_name,
};
use crate::commands::machine::Machine;
use crate::commands::registering::LOCK_TIMEOUT;
use crate::commands::shared_step::release_shared;
use crate::compose::runner::{ComposeRunner, RunnerError, delete_project_data};
use crate::ensure_cache::remove_checkout_entries;
use crate::error::ToolError;
use crate::instance_processes::{
    InstanceScope, ProcessControl, ProcessMarker, ProcessSummary, join_summaries,
};
use crate::kept_worktrees;
use crate::registry::record::{InstanceRecord, RegistryChange};
use crate::registry::store::RegistryStore;
use crate::session_leases;
use crate::shared::error::SharedError;
use crate::worktree_lock::WorktreeKey;

/// Whether the folder at `path` is gone: only a `NotFound` answer counts, so
/// an unreadable parent never makes a live checkout look deleted.
pub fn is_gone(path: &Path) -> bool {
    matches!(
        std::fs::symlink_metadata(path),
        Err(error) if error.kind() == ErrorKind::NotFound
    )
}

/// Whether the folder of `instance` is gone and the registry still holds the
/// very same entry: a folder recreated in the meantime keeps its data.
pub fn is_unchanged_and_gone(store: &RegistryStore, instance: &InstanceRecord) -> bool {
    is_gone(&instance.path)
        && store
            .read()
            .is_ok_and(|registry| registry.find(&instance.path) == Some(instance))
}

/// Whether the folder is still gone and another command already forgot the
/// instance.
pub fn is_already_forgotten(store: &RegistryStore, instance: &InstanceRecord) -> bool {
    is_gone(&instance.path)
        && store
            .read()
            .is_ok_and(|registry| registry.find(&instance.path).is_none())
}

/// What the unit of the app of an instance is doing, when systemd holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AppRemain {
    /// The unit is active, starting or stopping.
    Running,
    /// The unit is loaded and inactive.
    Stopped,
    /// The unit ended on an error and was not reset.
    Failed,
}

impl AppRemain {
    /// The word `ds` prints for it.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Stopped => "stopped",
            Self::Failed => "failed",
        }
    }
}

impl From<ActiveState> for AppRemain {
    fn from(state: ActiveState) -> Self {
        match state {
            ActiveState::Active | ActiveState::Activating | ActiveState::Deactivating => {
                Self::Running
            }
            ActiveState::Failed => Self::Failed,
            ActiveState::Inactive => Self::Stopped,
        }
    }
}

/// A database of the instance on a shared server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemainingDatabase {
    /// The shared server that holds it.
    pub server: String,
    /// Its name.
    pub database: String,
}

impl fmt::Display for RemainingDatabase {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} on {}", self.database, self.server)
    }
}

/// What a gone instance left behind. Networks are not data.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Remains {
    /// The names of its containers, stopped ones included.
    pub containers: Vec<String>,
    /// The names of its volumes.
    pub volumes: Vec<String>,
    /// Its databases on the shared servers.
    pub databases: Vec<RemainingDatabase>,
    /// Its app unit; `None` when systemd does not hold one.
    pub app: Option<AppRemain>,
    /// What devslot launched for it and still runs.
    pub processes: Vec<ProcessSummary>,
    /// The other processes still in the deleted folder: they block.
    pub in_folder: Vec<ProcessSummary>,
}

impl Remains {
    /// Whether there is nothing to lose by forgetting the instance.
    pub fn is_empty(&self) -> bool {
        self.containers.is_empty()
            && self.volumes.is_empty()
            && self.databases.is_empty()
            && self.app.is_none()
            && self.processes.is_empty()
            && self.in_folder.is_empty()
    }
}

/// The databases the registry assigns to `instance` on shared servers.
pub fn databases_of(instance: &InstanceRecord) -> Vec<RemainingDatabase> {
    instance
        .shared
        .iter()
        .filter_map(|shared| shared.assignment.as_ref())
        .filter_map(|assignment| Some((assignment, assignment.database_access()?)))
        .flat_map(|(assignment, access)| {
            access.databases().map(|database| RemainingDatabase {
                server: assignment.server.clone(),
                database: database.to_owned(),
            })
        })
        .collect()
}

/// Why what a gone instance left could not be listed: unknown, never empty.
#[derive(Debug, Error)]
pub enum SurveyError {
    /// Docker did not answer.
    #[error(transparent)]
    Docker(#[from] RunnerError),
    /// systemd refused.
    #[error(transparent)]
    Unit(#[from] UnitError),
    /// No user manager is reachable.
    #[error("the systemd user manager does not answer")]
    UnitsUnreachable,
}

/// Lists what `instance` left behind. Nothing is changed.
pub fn survey(
    runner: &dyn ComposeRunner,
    units: &dyn UnitManager,
    processes: &dyn ProcessControl,
    instance: &InstanceRecord,
) -> Result<Remains, SurveyError> {
    let mut listing = runner.list_containers()?;
    let containers = listing
        .project_containers
        .remove(&instance.name)
        .unwrap_or_default();
    Ok(Remains {
        containers,
        volumes: runner.project_volumes(&instance.name, None)?,
        databases: databases_of(instance),
        app: app_of(units, &instance.name)?,
        processes: launched_processes(processes, &instance.name),
        in_folder: processes_in_folder(processes, instance),
    })
}

/// The folder a launched process is looked for in: the one it started in is
/// gone, so any.
const ANYWHERE: &str = "/";

/// Only what devslot launched (`DEVSLOT_RUN`), never by port: a shell or an
/// editor opened from `ds env` outside the worktree must not be stopped.
fn launched_scope(name: &str) -> InstanceScope {
    InstanceScope {
        name: name.to_owned(),
        ports: Vec::new(),
        marker: ProcessMarker::Run,
    }
}

/// The processes devslot launched for the instance `name` that still run.
pub fn launched_processes(processes: &dyn ProcessControl, name: &str) -> Vec<ProcessSummary> {
    processes
        .find(Path::new(ANYWHERE), Some(&launched_scope(name)))
        .targets
}

/// The processes still in the deleted folder of `instance` that devslot did not
/// launch. One started by hand reads the `.env` block itself and carries no
/// marker: left alone it would reach the database of the next instance given
/// the same ports. Never signalled, one of them may be the user's shell.
pub fn processes_in_folder(
    processes: &dyn ProcessControl,
    instance: &InstanceRecord,
) -> Vec<ProcessSummary> {
    let launched = launched_processes(processes, &instance.name);
    let mut found = processes.find(&instance.path, None).others;
    found.retain(|process| !launched.contains(process));
    found
}

/// Processes that did not exit even after SIGKILL.
#[derive(Debug, Error)]
#[error("could not stop its processes ({})", join_summaries(.0))]
pub struct ProcessesSurvived(Vec<ProcessSummary>);

/// Stops what devslot launched for the instance `name`: left running, it would
/// reach the database of the next instance given the same ports.
pub fn stop_launched_processes(
    processes: &dyn ProcessControl,
    name: &str,
) -> Result<(), ProcessesSurvived> {
    let stopped = processes.stop(Path::new(ANYWHERE), Some(&launched_scope(name)));
    for line in stopped.report.stopped_lines() {
        eprintln!("{line}");
    }
    if stopped.survivors.is_empty() {
        return Ok(());
    }
    Err(ProcessesSurvived(stopped.survivors))
}

/// Why something of an instance still runs.
#[derive(Debug, Error)]
pub enum StopError {
    /// The app still runs.
    #[error("could not stop its app ({0})")]
    App(#[from] AppStopError),
    /// A process it launched is still there.
    #[error(transparent)]
    Processes(#[from] ProcessesSurvived),
    /// Docker did not stop a container.
    #[error("could not stop its containers ({0})")]
    Containers(#[from] RunnerError),
}

/// Stops the app, what devslot launched and the containers of the instance
/// `name`. Nothing is deleted.
pub fn stop_activity(
    units: &dyn UnitManager,
    processes: &dyn ProcessControl,
    runner: &dyn ComposeRunner,
    name: &str,
) -> Result<(), StopError> {
    stop_app(units, Path::new(SYSTEM_CGROUP_ROOT), name)?;
    stop_launched_processes(processes, name)?;
    runner.stop_containers(&runner.project_containers(name)?)?;
    Ok(())
}

/// The app unit of the instance `name`, asked by name in any state.
pub fn app_of(units: &dyn UnitManager, name: &str) -> Result<Option<AppRemain>, SurveyError> {
    if !units.is_reachable() {
        return Err(SurveyError::UnitsUnreachable);
    }
    let state = units.state(&unit_name(name))?;
    Ok(state.is_loaded.then(|| AppRemain::from(state.active)))
}

/// Why a gone instance stays in the registry.
#[derive(Debug, Error)]
pub enum DeletionError {
    /// The folder or the entry is not the one examined.
    #[error("its folder is back or its registry entry changed")]
    Changed,
    /// The app still runs.
    #[error("could not stop its app ({0})")]
    App(#[from] AppStopError),
    /// A process it launched is still there.
    #[error(transparent)]
    Processes(#[from] ProcessesSurvived),
    /// Docker kept something.
    #[error("could not delete its containers, volumes and networks ({0})")]
    Data(#[from] RunnerError),
    /// The shared server kept a database.
    #[error("could not drop its database on a shared server ({0})")]
    Shared(#[from] SharedError),
    /// The registry could not be written.
    #[error("could not forget it ({0})")]
    Registry(#[from] ToolError),
}

/// What the deletion of a gone instance acts through.
pub struct Deletion<'a> {
    /// The registry and the state folder.
    pub machine: &'a Machine,
    /// Docker.
    pub runner: &'a dyn ComposeRunner,
    /// The systemd user manager.
    pub units: &'a dyn UnitManager,
    /// The processes of the machine.
    pub processes: &'a dyn ProcessControl,
    /// Where the cgroups are, to stop an app without a manager.
    pub cgroup_root: &'a Path,
}

impl Deletion<'_> {
    /// Stops the app and what devslot launched, deletes the data, drops the shared database, then
    /// forgets the instance. Before each step the folder must still be gone
    /// and the entry unchanged. A failure keeps the entry.
    pub fn delete(&self, instance: &InstanceRecord) -> Result<(), DeletionError> {
        self.ensure_still_gone(instance)?;
        stop_app(self.units, self.cgroup_root, &instance.name)?;
        self.ensure_still_gone(instance)?;
        stop_launched_processes(self.processes, &instance.name)?;
        self.ensure_still_gone(instance)?;
        delete_project_data(self.runner, &instance.name)?;
        self.ensure_still_gone(instance)?;
        release_shared(self.machine, instance, None)?;
        self.forget(instance)
    }

    fn ensure_still_gone(&self, instance: &InstanceRecord) -> Result<(), DeletionError> {
        if is_unchanged_and_gone(&self.machine.store, instance) {
            return Ok(());
        }
        Err(DeletionError::Changed)
    }

    /// The entry is compared without the shared uses, which the release of the
    /// databases has just rewritten.
    fn forget(&self, instance: &InstanceRecord) -> Result<(), DeletionError> {
        let is_forgotten =
            self.machine
                .store
                .locked(LOCK_TIMEOUT, |locked| -> Result<bool, ToolError> {
                    let is_same = is_gone(&instance.path)
                        && locked
                            .registry()
                            .find(&instance.path)
                            .is_some_and(|current| current.name == instance.name);
                    if is_same {
                        locked.apply(&[RegistryChange::RemoveInstance(instance.path.clone())])?;
                    }
                    Ok(is_same)
                })?;
        if !is_forgotten {
            return Err(DeletionError::Changed);
        }
        forget_instance_state(self.machine.paths.state_directory(), instance);
        Ok(())
    }
}

/// Deletes the state files devslot keeps about an instance it forgot.
pub fn forget_instance_state(state_directory: &Path, instance: &InstanceRecord) {
    let key = WorktreeKey::of_registered(&instance.path);
    remove_checkout_entries(state_directory, &instance.path);
    forget_fingerprint(state_directory, &instance.name);
    kept_worktrees::forget(state_directory, &key);
    session_leases::clear(state_directory, &key);
}

/// A registry on disk and its entries, for tests.
#[cfg(test)]
pub mod testing {
    use std::cell::RefCell;
    use std::ffi::OsString;
    use std::path::Path;

    use crate::commands::machine::Machine;
    use crate::commands::registering::LOCK_TIMEOUT;
    use crate::error::ToolError;
    use crate::instance_processes::{
        InstanceScope, ProcessControl, ProcessReport, ProcessSummary, Requester, SessionProcess,
        StopReport,
    };
    use crate::paths::{DevslotPaths, PathVariables};
    use crate::port_range::PortRange;
    use crate::registry::record::InstanceRecord;
    use crate::registry::store::RegistryStore;

    /// Processes a test says devslot launched: stopping one removes it,
    /// unless it is a survivor.
    #[derive(Debug, Default)]
    pub struct FakeLaunched {
        running: RefCell<Vec<(String, ProcessSummary)>>,
        survivors: Vec<ProcessSummary>,
        in_folder: Vec<ProcessSummary>,
    }

    impl FakeLaunched {
        /// A process launched for `name`, which stops.
        pub fn running(name: &str, pid: i32) -> Self {
            let process = ProcessSummary {
                pid,
                comm: "worker".to_owned(),
            };
            Self {
                running: RefCell::new(vec![(name.to_owned(), process)]),
                survivors: Vec::new(),
                in_folder: Vec::new(),
            }
        }

        /// A process devslot did not launch, left in the deleted folder.
        pub fn left_in_folder(pid: i32) -> Self {
            Self {
                in_folder: vec![ProcessSummary {
                    pid,
                    comm: "node".to_owned(),
                }],
                ..Self::default()
            }
        }

        /// A process launched for `name`, which outlives SIGKILL.
        pub fn surviving(name: &str, pid: i32) -> Self {
            let mut launched = Self::running(name, pid);
            launched.survivors = launched.targets_of(name);
            launched
        }

        /// The processes of `name` still running.
        pub fn targets_of(&self, name: &str) -> Vec<ProcessSummary> {
            self.running
                .borrow()
                .iter()
                .filter(|(owner, _)| owner == name)
                .map(|(_, process)| process.clone())
                .collect()
        }
    }

    impl ProcessControl for FakeLaunched {
        fn find(&self, _worktree: &Path, scope: Option<&InstanceScope>) -> ProcessReport {
            ProcessReport {
                targets: scope.map_or_default(|scope| self.targets_of(&scope.name)),
                others: match scope {
                    Some(_) => Vec::new(),
                    None => self.in_folder.clone(),
                },
            }
        }

        fn stop(&self, worktree: &Path, scope: Option<&InstanceScope>) -> StopReport {
            let found = self.find(worktree, scope);
            self.running
                .borrow_mut()
                .retain(|(_, process)| self.survivors.contains(process));
            StopReport {
                report: found,
                survivors: self.survivors.clone(),
            }
        }

        fn foreign(
            &self,
            _worktree: &Path,
            _scope: Option<&InstanceScope>,
            _requester: Requester,
        ) -> Vec<ProcessSummary> {
            Vec::new()
        }

        fn is_session_alive(&self, _session: SessionProcess) -> bool {
            false
        }

        fn own_session(&self, _requester: Requester) -> Option<SessionProcess> {
            None
        }
    }

    /// An entry for `path`.
    pub fn record(path: &Path, name: &str, first: u16) -> InstanceRecord {
        InstanceRecord {
            path: path.to_path_buf(),
            name: name.to_owned(),
            slot: 1,
            range: PortRange {
                first,
                last: first + 49,
            },
            ports: Vec::new(),
            host: format!("{name}.localhost"),
            web_port_variable: None,
            origin: None,
            services: None,
            shared: Vec::new(),
            is_host_unsaved: false,
            note: crate::worktree_note::WorktreeNote::default(),
        }
    }

    /// A machine whose files live under `directory`.
    pub fn machine_in(directory: &Path) -> Machine {
        let paths = DevslotPaths::from_variables(&PathVariables {
            config_home: Some(OsString::from(directory.join("config"))),
            state_home: Some(OsString::from(directory.join("state"))),
            home: None,
        })
        .unwrap();
        let store = RegistryStore::new(paths.clone());
        Machine { paths, store }
    }

    /// Writes `instances` to the registry of `machine`.
    pub fn saved(machine: &Machine, instances: &[&InstanceRecord]) {
        machine
            .store
            .locked(LOCK_TIMEOUT, |locked| -> Result<(), ToolError> {
                for instance in instances {
                    locked.save_instance(instance)?;
                }
                Ok(())
            })
            .unwrap();
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::app_unit::testing::FakeUnits;
    use crate::compose::runner::testing::FakeComposeRunner;
    use testing::{FakeLaunched, machine_in, record, saved};

    const NO_CGROUPS: &str = "/nonexistent/cgroup";

    #[test]
    fn should_tell_a_deleted_folder_from_one_that_exists() {
        let directory = tempfile::tempdir().unwrap();

        assert!(!is_gone(directory.path()));
        assert!(is_gone(&directory.path().join("deleted")));
    }

    #[test]
    fn should_tell_a_gone_instance_that_another_command_already_forgot() {
        let directory = tempfile::tempdir().unwrap();
        let machine = machine_in(directory.path());
        let kept = record(&directory.path().join("kept"), "a-1", 20050);
        let forgotten = record(&directory.path().join("forgotten"), "b-1", 20100);
        saved(&machine, &[&kept]);

        assert!(is_already_forgotten(&machine.store, &forgotten));
        assert!(!is_already_forgotten(&machine.store, &kept));
    }

    #[test]
    fn should_not_call_a_dangling_symlink_gone() {
        let directory = tempfile::tempdir().unwrap();
        let link = directory.path().join("link");
        std::os::unix::fs::symlink(directory.path().join("nowhere"), &link).unwrap();

        assert!(!is_gone(&link));
    }

    #[test]
    fn should_not_call_a_path_gone_when_its_parent_cannot_be_read() {
        let file = tempfile::NamedTempFile::new().unwrap();

        assert!(!is_gone(&file.path().join("inside")));
    }

    #[test]
    fn should_list_the_containers_volumes_and_app_of_the_instance_only() {
        let runner = FakeComposeRunner::default()
            .with_listed_containers("a-1", vec!["a-1-db-1".to_owned()])
            .with_listed_containers("b-1", vec!["b-1-db-1".to_owned()])
            .with_volumes(vec!["a-1_data".to_owned()]);
        let units = FakeUnits::default().with_running(&unit_name("a-1"));

        let processes = FakeLaunched::default();

        let remains = survey(
            &runner,
            &units,
            &processes,
            &record(Path::new("/gone/a"), "a-1", 20050),
        );

        assert_eq!(
            remains.unwrap(),
            Remains {
                containers: vec!["a-1-db-1".to_owned()],
                volumes: vec!["a-1_data".to_owned()],
                databases: Vec::new(),
                app: Some(AppRemain::Running),
                processes: Vec::new(),
                in_folder: Vec::new(),
            }
        );
    }

    #[test]
    fn should_report_the_remains_as_unknown_when_systemd_does_not_answer() {
        let units = FakeUnits::unreachable();

        let remains = survey(
            &FakeComposeRunner::default(),
            &units,
            &FakeLaunched::default(),
            &record(Path::new("/gone/a"), "a-1", 20050),
        );

        assert!(matches!(remains, Err(SurveyError::UnitsUnreachable)));
    }

    #[test]
    fn should_forget_the_deleted_instance_and_keep_its_neighbour() {
        let directory = tempfile::tempdir().unwrap();
        let machine = machine_in(directory.path());
        let gone = record(&directory.path().join("gone"), "a-1", 20050);
        let other = record(&directory.path().join("other"), "b-1", 20100);
        saved(&machine, &[&gone, &other]);
        let runner = FakeComposeRunner::default();

        Deletion {
            machine: &machine,
            runner: &runner,
            units: &FakeUnits::default(),
            processes: &FakeLaunched::default(),
            cgroup_root: Path::new(NO_CGROUPS),
        }
        .delete(&gone)
        .unwrap();

        let registry = machine.store.read().unwrap();
        assert!(registry.find(&gone.path).is_none());
        assert!(registry.find(&other.path).is_some());
        assert!(runner.calls().iter().all(|call| call.project != "b-1"));
    }

    #[test]
    fn should_delete_nothing_when_the_folder_came_back() {
        let directory = tempfile::tempdir().unwrap();
        let machine = machine_in(directory.path());
        let back = record(&directory.path().join("back"), "a-1", 20050);
        saved(&machine, &[&back]);
        std::fs::create_dir(&back.path).unwrap();
        let runner = FakeComposeRunner::default();

        let result = Deletion {
            machine: &machine,
            runner: &runner,
            units: &FakeUnits::default(),
            processes: &FakeLaunched::default(),
            cgroup_root: Path::new(NO_CGROUPS),
        }
        .delete(&back);

        assert!(matches!(result, Err(DeletionError::Changed)));
        assert_eq!(runner.calls(), vec![]);
        assert!(machine.store.read().unwrap().find(&back.path).is_some());
    }

    #[test]
    fn should_stop_what_devslot_launched_for_the_instance_only() {
        let directory = tempfile::tempdir().unwrap();
        let machine = machine_in(directory.path());
        let gone = record(&directory.path().join("gone"), "a-1", 20050);
        saved(&machine, &[&gone]);
        let processes = FakeLaunched::running("a-1", 4100);

        Deletion {
            machine: &machine,
            runner: &FakeComposeRunner::default(),
            units: &FakeUnits::default(),
            processes: &processes,
            cgroup_root: Path::new(NO_CGROUPS),
        }
        .delete(&gone)
        .unwrap();

        assert_eq!(processes.targets_of("a-1"), Vec::new());
    }

    #[test]
    fn should_keep_the_data_and_the_entry_while_a_process_survives() {
        let directory = tempfile::tempdir().unwrap();
        let machine = machine_in(directory.path());
        let gone = record(&directory.path().join("gone"), "a-1", 20050);
        saved(&machine, &[&gone]);
        let runner = FakeComposeRunner::default();

        let result = Deletion {
            machine: &machine,
            runner: &runner,
            units: &FakeUnits::default(),
            processes: &FakeLaunched::surviving("a-1", 4100),
            cgroup_root: Path::new(NO_CGROUPS),
        }
        .delete(&gone);

        assert!(matches!(result, Err(DeletionError::Processes(_))));
        assert_eq!(runner.calls(), vec![]);
        assert!(machine.store.read().unwrap().find(&gone.path).is_some());
    }
}
