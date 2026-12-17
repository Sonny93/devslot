//! `ds down`: stop the processes and the services of this checkout's instance,
//! keeping its data.

use std::path::Path;

use crate::app_unit::{SystemdUserManager, UnitManager, forget_fingerprint, unit_name};
use crate::cli::args::DownArguments;
use crate::cli::exit_code;
use crate::commands::docker_step::checked_step;
use crate::commands::machine::{Machine, Target, load_instance_context, resolve_target};
use crate::commands::worktree_removal::scope_of;
use crate::compose::runner::{ComposeRunner, ComposeTarget, DockerRunner};
use crate::error::ToolError;
use crate::instance_processes::{InstanceScope, ProcessControl, ProcessMarker, SystemProcesses};
use crate::project_config::ProjectConfig;

const NOT_REGISTERED_MESSAGE: &str = "ds: error: this checkout is not registered; nothing to stop";
const NO_APP_MESSAGE: &str = "ds: this checkout has no run key: no app to stop";
const NO_MANAGER_MESSAGE: &str = "ds: error: the systemd user manager cannot be reached from this process: the app was not stopped";

/// Stops the processes, then the services, of the instance of the current
/// checkout; with `--app-only`, the app unit alone.
pub fn run_down(arguments: &DownArguments) -> Result<u8, ToolError> {
    let checkout = match resolve_target(arguments.target.instance.as_deref())? {
        Target::Checkout(checkout) => checkout,
        Target::Refused(code) => return Ok(code),
    };
    let machine = Machine::from_process()?;
    let registry = machine.store.read()?;
    let Some(instance) = registry.find(&checkout.root) else {
        eprintln!("{NOT_REGISTERED_MESSAGE}");
        return Ok(exit_code::ERROR);
    };
    if arguments.app_only {
        let has_app = ProjectConfig::load(&checkout.root)?.run.is_some();
        let code = stop_app_only(&SystemdUserManager::new(), &instance.name, has_app);
        forget_fingerprint(machine.paths.state_directory(), &instance.name);
        return Ok(code);
    }
    let context = load_instance_context(&checkout, instance)?;
    let code = stop_instance(
        &SystemdUserManager::new(),
        &SystemProcesses,
        &DockerRunner::from_environment(),
        &checkout.root,
        &InstanceScope {
            marker: ProcessMarker::Run,
            ..scope_of(instance)
        },
        &context.target,
    )?;
    forget_fingerprint(machine.paths.state_directory(), &instance.name);
    Ok(code)
}

/// Stops the app unit of the instance and nothing else: 0 when it is stopped
/// or there is no app, 1 when it survived or the manager cannot be asked.
/// Unlike `ds down`, no later pass of processes could stop it instead.
pub fn stop_app_only(units: &dyn UnitManager, instance_name: &str, has_app: bool) -> u8 {
    if !has_app {
        eprintln!("{NO_APP_MESSAGE}");
        return exit_code::SUCCESS;
    }
    if !units.is_reachable() {
        eprintln!("{NO_MANAGER_MESSAGE}");
        return exit_code::ERROR;
    }
    if stop_unit(units, instance_name) {
        return exit_code::ERROR;
    }
    eprintln!("ds: the app of {instance_name} is stopped");
    exit_code::SUCCESS
}

/// Stops the app unit, then the processes of the instance, then its services
/// (even when something survived); 0 when all stopped, 1 when the unit or a
/// process survived or Compose failed.
pub fn stop_instance(
    units: &dyn UnitManager,
    processes: &dyn ProcessControl,
    runner: &dyn ComposeRunner,
    root: &Path,
    scope: &InstanceScope,
    target: &ComposeTarget,
) -> Result<u8, ToolError> {
    let is_unit_left = stop_unit(units, &scope.name);
    let survivors_remain = stop_processes(processes, root, scope);
    let services_code = stop_services(runner, target)?;
    if is_unit_left || survivors_remain {
        return Ok(exit_code::ERROR);
    }
    Ok(services_code)
}

/// Stops the systemd unit of the app and clears its failed mark; true when it
/// could not be stopped. Without a reachable manager there is nothing to ask:
/// the processes pass below still finds what carries the instance marker.
fn stop_unit(units: &dyn UnitManager, instance_name: &str) -> bool {
    if !units.is_reachable() {
        eprintln!(
            "ds: warning: the systemd user manager cannot be reached from this process: the app unit of {instance_name} was not stopped through systemd"
        );
        return false;
    }
    match units.stop(&unit_name(instance_name)) {
        Ok(()) => false,
        Err(error) => {
            eprintln!("ds: error: the app of {instance_name} could not be stopped: {error}");
            true
        }
    }
}

/// Stops the processes of the instance and says what happened; true when a
/// targeted process is still running.
fn stop_processes(processes: &dyn ProcessControl, root: &Path, scope: &InstanceScope) -> bool {
    let stopped = processes.stop(root, Some(scope));
    for line in stopped.report.stopped_lines() {
        eprintln!("{line}");
    }
    for survivor in &stopped.survivors {
        eprintln!("ds: error: {survivor} is still running and could not be stopped");
    }
    if let Some(line) = stopped.report.still_running_line(root) {
        eprintln!("{line}");
    }
    !stopped.survivors.is_empty()
}

/// `down` on the target; 0 when it worked, 1 when Compose failed.
pub fn stop_services(runner: &dyn ComposeRunner, target: &ComposeTarget) -> Result<u8, ToolError> {
    let message = format!(
        "ds: error: the services of {} did not stop; see the Compose output above",
        target.project_name
    );
    if checked_step(runner.down(target), &message)?.is_none() {
        return Ok(exit_code::ERROR);
    }
    eprintln!("ds: the services of {} are stopped", target.project_name);
    Ok(exit_code::SUCCESS)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;

    use super::*;
    use crate::app_unit::testing::FakeUnits;
    use crate::compose::runner::testing::FakeComposeRunner;
    use crate::instance_processes::{
        ProcessReport, ProcessSummary, Requester, SessionProcess, StopReport,
    };

    struct FakeProcesses<'runner> {
        runner: &'runner FakeComposeRunner,
        outcome: StopReport,
        compose_calls_when_stopped: Cell<Option<usize>>,
        scope_seen: RefCell<Option<InstanceScope>>,
    }

    impl<'runner> FakeProcesses<'runner> {
        fn stopping(runner: &'runner FakeComposeRunner, outcome: StopReport) -> Self {
            Self {
                runner,
                outcome,
                compose_calls_when_stopped: Cell::new(None),
                scope_seen: RefCell::new(None),
            }
        }
    }

    impl ProcessControl for FakeProcesses<'_> {
        fn find(&self, _worktree: &Path, _scope: Option<&InstanceScope>) -> ProcessReport {
            ProcessReport::default()
        }

        fn stop(&self, _worktree: &Path, scope: Option<&InstanceScope>) -> StopReport {
            self.compose_calls_when_stopped
                .set(Some(self.runner.calls().len()));
            *self.scope_seen.borrow_mut() = scope.cloned();
            self.outcome.clone()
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

    fn summary(pid: i32, comm: &str) -> ProcessSummary {
        ProcessSummary {
            pid,
            comm: comm.to_owned(),
        }
    }

    fn scope() -> InstanceScope {
        InstanceScope {
            name: "app-3f2a".to_owned(),
            ports: vec![4100, 4101],
            marker: ProcessMarker::Run,
        }
    }

    fn stopped_server() -> StopReport {
        StopReport {
            report: ProcessReport {
                targets: vec![summary(42, "node")],
                others: vec![],
            },
            survivors: vec![],
        }
    }

    fn surviving_server() -> StopReport {
        StopReport {
            report: ProcessReport {
                targets: vec![],
                others: vec![summary(42, "node")],
            },
            survivors: vec![summary(42, "node")],
        }
    }

    fn target(files: Vec<PathBuf>) -> ComposeTarget {
        ComposeTarget {
            project_name: "app-3f2a".to_owned(),
            files,
            working_directory: PathBuf::from("/work/app"),
            environment: vec![],
        }
    }

    fn down(processes: &FakeProcesses, runner: &FakeComposeRunner) -> u8 {
        down_with(&FakeUnits::default(), processes, runner)
    }

    fn down_with(units: &FakeUnits, processes: &FakeProcesses, runner: &FakeComposeRunner) -> u8 {
        stop_instance(
            units,
            processes,
            runner,
            Path::new("/work/app"),
            &scope(),
            &target(vec![]),
        )
        .unwrap()
    }

    #[test]
    fn should_exit_0_and_call_down_once_when_compose_succeeds() {
        let runner = FakeComposeRunner::default();

        let code = stop_services(&runner, &target(vec![])).unwrap();

        assert_eq!(code, 0);
        assert_eq!(runner.calls().len(), 1);
        assert_eq!(runner.calls()[0].command, "down");
    }

    #[test]
    fn should_exit_1_when_compose_fails() {
        let runner = FakeComposeRunner::default().with_failing_commands(vec!["down"]);

        assert_eq!(stop_services(&runner, &target(vec![])).unwrap(), 1);
    }

    #[test]
    fn should_pass_the_compose_files_of_the_target() {
        let runner = FakeComposeRunner::default();
        let files = vec![PathBuf::from("/work/app/dev.compose.yml")];

        stop_services(&runner, &target(files.clone())).unwrap();

        assert_eq!(runner.calls()[0].files, files);
    }

    #[test]
    fn should_stop_the_processes_with_the_instance_scope_before_compose_down() {
        let runner = FakeComposeRunner::default();
        let processes = FakeProcesses::stopping(&runner, stopped_server());

        let code = down(&processes, &runner);

        assert_eq!(code, 0);
        assert_eq!(processes.compose_calls_when_stopped.get(), Some(0));
        assert_eq!(*processes.scope_seen.borrow(), Some(scope()));
        assert_eq!(runner.calls().len(), 1);
        assert_eq!(runner.calls()[0].command, "down");
    }

    #[test]
    fn should_exit_1_and_still_call_compose_down_when_a_process_survives() {
        let runner = FakeComposeRunner::default();
        let processes = FakeProcesses::stopping(&runner, surviving_server());

        let code = down(&processes, &runner);

        assert_eq!(code, 1);
        assert_eq!(runner.calls().len(), 1);
        assert_eq!(runner.calls()[0].command, "down");
    }

    #[test]
    fn should_stop_the_app_unit_and_leave_nothing_failed() {
        let runner = FakeComposeRunner::default();
        let processes = FakeProcesses::stopping(&runner, stopped_server());
        let units = FakeUnits::default().with_failed(&unit_name("app-3f2a"));

        let code = down_with(&units, &processes, &runner);

        assert_eq!(code, 0);
        assert!(!units.holds(&unit_name("app-3f2a")));
        assert_eq!(
            units.calls(),
            vec![format!("stop {}", unit_name("app-3f2a"))]
        );
    }

    #[test]
    fn should_leave_the_unit_of_another_instance_running() {
        let runner = FakeComposeRunner::default();
        let processes = FakeProcesses::stopping(&runner, stopped_server());
        let units = FakeUnits::default()
            .with_running(&unit_name("app-3f2a"))
            .with_running(&unit_name("other-9c1d"));

        down_with(&units, &processes, &runner);

        assert!(units.holds(&unit_name("other-9c1d")));
    }

    #[test]
    fn should_exit_1_but_still_stop_the_rest_when_the_unit_cannot_be_stopped() {
        let runner = FakeComposeRunner::default();
        let processes = FakeProcesses::stopping(&runner, stopped_server());
        let units = FakeUnits::default()
            .with_running(&unit_name("app-3f2a"))
            .with_failing_stop();

        let code = down_with(&units, &processes, &runner);

        assert_eq!(code, 1);
        assert_eq!(runner.calls()[0].command, "down");
    }

    #[test]
    fn should_warn_and_go_on_when_the_user_manager_cannot_be_reached() {
        let runner = FakeComposeRunner::default();
        let processes = FakeProcesses::stopping(&runner, stopped_server());
        let units = FakeUnits::unreachable();

        let code = down_with(&units, &processes, &runner);

        assert_eq!(code, 0);
        assert_eq!(units.calls(), Vec::<String>::new());
        assert_eq!(runner.calls()[0].command, "down");
    }

    #[test]
    fn should_exit_1_when_compose_fails_after_the_processes_stopped() {
        let runner = FakeComposeRunner::default().with_failing_commands(vec!["down"]);
        let processes = FakeProcesses::stopping(&runner, stopped_server());

        assert_eq!(down(&processes, &runner), 1);
    }

    #[test]
    fn should_exit_0_when_there_is_no_process_to_stop() {
        let runner = FakeComposeRunner::default();
        let processes = FakeProcesses::stopping(&runner, StopReport::default());

        assert_eq!(down(&processes, &runner), 0);
    }

    #[test]
    fn should_stop_only_the_unit_of_the_instance_when_the_app_alone_is_stopped() {
        let units = FakeUnits::default()
            .with_failed(&unit_name("app-3f2a"))
            .with_running(&unit_name("other-9c1d"));

        let code = stop_app_only(&units, "app-3f2a", true);

        assert_eq!(code, 0);
        assert!(!units.holds(&unit_name("app-3f2a")));
        assert!(units.holds(&unit_name("other-9c1d")));
        assert_eq!(
            units.calls(),
            vec![format!("stop {}", unit_name("app-3f2a"))]
        );
    }

    #[test]
    fn should_exit_0_without_asking_systemd_when_there_is_no_app_to_stop() {
        let units = FakeUnits::default();

        let code = stop_app_only(&units, "app-3f2a", false);

        assert_eq!(code, 0);
        assert_eq!(units.calls().len(), 0);
    }

    #[test]
    fn should_exit_1_when_the_unit_survives_the_stop_of_the_app_alone() {
        let units = FakeUnits::default()
            .with_running(&unit_name("app-3f2a"))
            .with_failing_stop();

        assert_eq!(stop_app_only(&units, "app-3f2a", true), 1);
    }

    #[test]
    fn should_exit_1_when_the_manager_cannot_be_reached_for_the_app_alone() {
        let units = FakeUnits::unreachable();

        assert_eq!(stop_app_only(&units, "app-3f2a", true), 1);
        assert_eq!(units.calls().len(), 0);
    }
}
