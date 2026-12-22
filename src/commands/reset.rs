//! `ds reset [service]`: delete the data of this checkout's instance, then
//! start the services again. Without a service, an app that was running is
//! stopped before anything is deleted and started again afterwards.

use crate::analysis::{CheckoutAnalysis, ProbeOutcome, ProbeScope, rejection_finding};
use crate::app_unit::{ActiveState, SystemdUserManager, UnitManager, unit_name};
use crate::checkout::Checkout;
use crate::cli::exit_code;
use crate::commands::docker_step::checked_step;
use crate::commands::internal::is_in_own_unit;
use crate::commands::isolation_gate::is_model_isolated;
use crate::commands::machine::{InstanceContext, Machine, load_instance_context, locate_checkout};
use crate::commands::shared_step::{
    is_switched_service, kept_mailboxes, prepare_shared, reset_shared,
};
use crate::commands::up::{AppSetup, own_published_ports, start_app};
use crate::compose::model::ComposeConfig;
use crate::compose::runner::{ComposeRunner, ComposeTarget, DockerRunner, delete_project_data};
use crate::docker::DockerCompose;
use crate::effective_port::effective_ports;
use crate::error::ToolError;
use crate::global_config::GlobalConfig;
use crate::kept_worktrees;
use crate::port_check::busy_ports;
use crate::port_probe::SystemPortProbe;
use crate::registry::record::InstanceRecord;
use crate::reset_plan::{ServiceReset, plan_service_reset};
use crate::session_leases;

const NOT_REGISTERED_MESSAGE: &str = "ds: error: this checkout is not registered; nothing to reset";
const UNCHECKED_APP_MESSAGE: &str = "ds: warning: the systemd user manager cannot be reached from this process: the app was neither checked nor started again";
const APP_STILL_RUNS_MESSAGE: &str = "ds: the app still runs; ds restart replays its preparation";
const RUN_BY_THE_APP_MESSAGE: &str = "ds: error: ds reset was run by the app it has to stop: nothing was deleted; run it from a shell outside the app";
const RUN_KEY_GONE_MESSAGE: &str = "ds: error: the data is reset, but the app was stopped and not started again: devslot.toml has no run key any more";
const APP_NOT_STARTED_MESSAGE: &str =
    "ds: error: the data is reset, but the app failed to start again";
const APP_LEFT_STOPPED_MESSAGE: &str =
    "ds: error: the app was stopped and not started again; ds up starts it once the error is fixed";

/// Resets the data of the whole instance, or of one service.
pub fn run_reset(service: Option<&str>) -> Result<u8, ToolError> {
    let checkout = locate_checkout()?;
    let machine = Machine::from_process()?;
    let registry = machine.store.read()?;
    let Some(instance) = registry.find(&checkout.root) else {
        eprintln!("{NOT_REGISTERED_MESSAGE}");
        return Ok(exit_code::ERROR);
    };
    session_leases::record_current_session(machine.paths.state_directory(), &checkout);
    kept_worktrees::forget_worktree(machine.paths.state_directory(), &checkout.root);
    let context = load_instance_context(&checkout, instance)?;
    eprintln!(
        "ds: resetting the data of {} ({})",
        instance.name,
        instance.path.display()
    );
    let runner = DockerRunner::from_environment();
    let code = match service {
        None => return reset_instance(&runner, &machine, &checkout, instance, &context),
        Some(name) if is_switched_service(instance, name) => {
            reset_shared_databases(&machine, instance, Some(name))
        }
        Some(service) => reset_one_service(&runner, &checkout, &context.target, service)?,
    };
    if code == exit_code::SUCCESS {
        report_running_app(&SystemdUserManager::new(), &instance.name);
    }
    Ok(code)
}

fn reset_instance(
    runner: &dyn ComposeRunner,
    machine: &Machine,
    checkout: &Checkout,
    instance: &InstanceRecord,
    context: &InstanceContext,
) -> Result<u8, ToolError> {
    let global = GlobalConfig::load(&machine.paths.config_file)?;
    let manager = SystemdUserManager::new();
    let app = ResetApp {
        units: &manager,
        instance_name: &instance.name,
        is_caller: is_in_own_unit(&instance.name),
        has_run_key: context.config.run.is_some(),
        start: &|| restart_app(runner, &manager, machine, checkout, &global, instance),
    };
    let reset_databases = || reset_shared_databases(machine, instance, None);
    reset_everything(
        runner,
        &context.target,
        context.has_compose_file,
        &app,
        &reset_databases,
    )
}

/// Prepares and checks what `ds up` does before it starts the app, then starts it.
fn restart_app(
    runner: &dyn ComposeRunner,
    manager: &dyn UnitManager,
    machine: &Machine,
    checkout: &Checkout,
    global: &GlobalConfig,
    instance: &InstanceRecord,
) -> Result<u8, ToolError> {
    let instance = prepare_shared(checkout, machine, global, instance.clone())?;
    let context = load_instance_context(checkout, &instance)?;
    let busy = busy_ports(
        &effective_ports(&instance, &context.config.env),
        true,
        &own_published_ports(runner, &context.target),
        &SystemPortProbe,
    );
    if !busy.is_empty() {
        for port in &busy {
            eprintln!("{}", port.message());
        }
        return Ok(exit_code::PORT_BUSY);
    }
    start_app(
        manager,
        &AppSetup {
            checkout_root: &checkout.root,
            instance: &instance,
            context: &context,
            global,
            state_directory: machine.paths.state_directory(),
            is_wait_skipped: false,
        },
    )
}

fn reset_shared_databases(
    machine: &Machine,
    instance: &InstanceRecord,
    service: Option<&str>,
) -> u8 {
    match reset_shared(machine, instance, service) {
        Ok(count) => {
            if count > 0 {
                eprintln!("ds: the database on the shared server is empty again");
            }
            for server in kept_mailboxes(instance, service) {
                eprintln!(
                    "ds: the mails on {server} are kept, every instance reads that mailbox; `ds shared reset {server}` empties it"
                );
            }
            exit_code::SUCCESS
        }
        Err(error) => {
            eprintln!("ds: error: the database on the shared server was not reset ({error})");
            exit_code::ERROR
        }
    }
}

/// The app of the instance, as a reset of the whole instance sees it.
pub struct ResetApp<'a> {
    /// The user manager that runs the app.
    pub units: &'a dyn UnitManager,
    /// The name of the instance.
    pub instance_name: &'a str,
    /// Whether this reset runs inside the app, which stopping would kill.
    pub is_caller: bool,
    /// Whether `devslot.toml` still has a `run` key.
    pub has_run_key: bool,
    /// Starts the app the way `ds up` does and returns its exit code.
    pub start: &'a dyn Fn() -> Result<u8, ToolError>,
}

/// What became of the app before the data is deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppStop {
    /// It was running and is stopped now: it is started again afterwards.
    Stopped,
    /// There is nothing to start again.
    NotRunning,
    /// It could not be stopped: nothing may be deleted.
    Failed,
}

/// Stops the running app, deletes the data of the instance, starts the services
/// again and empties its shared databases, then starts the app again. Nothing is
/// stopped or deleted when the resolved model is not isolated.
pub fn reset_everything(
    runner: &dyn ComposeRunner,
    target: &ComposeTarget,
    has_compose_file: bool,
    app: &ResetApp<'_>,
    reset_databases: &dyn Fn() -> u8,
) -> Result<u8, ToolError> {
    if has_compose_file && !is_model_isolated(runner, target)? {
        return Ok(exit_code::ERROR);
    }
    let stop = stop_running_app(app)?;
    if stop == AppStop::Failed {
        return Ok(exit_code::ERROR);
    }
    let outcome = delete_and_restart(runner, target, has_compose_file).map(|code| {
        if code == exit_code::SUCCESS {
            reset_databases()
        } else {
            code
        }
    });
    if stop == AppStop::NotRunning {
        return outcome;
    }
    if !matches!(outcome, Ok(exit_code::SUCCESS)) {
        eprintln!("{APP_LEFT_STOPPED_MESSAGE}");
        return outcome;
    }
    Ok(start_again(app))
}

fn stop_running_app(app: &ResetApp<'_>) -> Result<AppStop, ToolError> {
    if !app.units.is_reachable() {
        eprintln!("{UNCHECKED_APP_MESSAGE}");
        return Ok(AppStop::NotRunning);
    }
    let unit = unit_name(app.instance_name);
    let state = app.units.state(&unit)?;
    if !state.is_running() && state.active != ActiveState::Deactivating {
        return Ok(AppStop::NotRunning);
    }
    if app.is_caller {
        eprintln!("{RUN_BY_THE_APP_MESSAGE}");
        return Ok(AppStop::Failed);
    }
    if let Err(error) = app.units.stop(&unit) {
        eprintln!(
            "ds: error: the app of {} could not be stopped, nothing was deleted: {error}",
            app.instance_name
        );
        return Ok(AppStop::Failed);
    }
    if state.is_running() {
        Ok(AppStop::Stopped)
    } else {
        Ok(AppStop::NotRunning)
    }
}

fn start_again(app: &ResetApp<'_>) -> u8 {
    if !app.has_run_key {
        eprintln!("{RUN_KEY_GONE_MESSAGE}");
        return exit_code::APP_FAILED;
    }
    match (app.start)() {
        Ok(exit_code::SUCCESS) => return exit_code::SUCCESS,
        Ok(_) => {}
        Err(error) => eprintln!("ds: error: {error}"),
    }
    eprintln!("{APP_NOT_STARTED_MESSAGE}");
    exit_code::APP_FAILED
}

/// Deletes the containers, volumes and networks of the project by label, then
/// `up` when the checkout has a compose file.
fn delete_and_restart(
    runner: &dyn ComposeRunner,
    target: &ComposeTarget,
    has_compose_file: bool,
) -> Result<u8, ToolError> {
    let name = &target.project_name;
    let delete_message = format!("ds: error: the data of {name} was not deleted");
    if checked_step(delete_project_data(runner, name), &delete_message)?.is_none() {
        return Ok(exit_code::ERROR);
    }
    if !has_compose_file {
        return Ok(exit_code::SUCCESS);
    }
    let up_message = format!(
        "ds: error: the services of {name} did not start again; see the Compose output above"
    );
    if checked_step(runner.up(target, &[]), &up_message)?.is_none() {
        return Ok(exit_code::ERROR);
    }
    Ok(exit_code::SUCCESS)
}

/// Says that the app was left running after the reset of one service.
fn report_running_app(units: &dyn UnitManager, instance_name: &str) {
    let is_running = units.is_reachable()
        && units
            .state(&unit_name(instance_name))
            .is_ok_and(|state| state.is_running());
    if is_running {
        eprintln!("{APP_STILL_RUNS_MESSAGE}");
    }
}

fn reset_one_service(
    runner: &dyn ComposeRunner,
    checkout: &Checkout,
    target: &ComposeTarget,
    service: &str,
) -> Result<u8, ToolError> {
    let Some(model) = read_dev_model(checkout)? else {
        return Ok(exit_code::ERROR);
    };
    let plan = match plan_service_reset(&model, service) {
        Ok(plan) => plan,
        Err(refusal) => {
            eprintln!("ds: error: {refusal}");
            return Ok(exit_code::ERROR);
        }
    };
    reset_service(runner, target, service, &plan)
}

fn read_dev_model(checkout: &Checkout) -> Result<Option<ComposeConfig>, ToolError> {
    let compose = DockerCompose::from_environment(&checkout.root);
    let analysis = CheckoutAnalysis::analyze(checkout, &compose, ProbeScope::DevComposeOnly)?;
    let Some(dev_file) = analysis.dev_file().map(str::to_owned) else {
        eprintln!("ds: error: no compose file: there is no service to reset");
        return Ok(None);
    };
    let probed = analysis
        .probed_files
        .into_iter()
        .find(|file| file.name == dev_file);
    if let Some(ProbeOutcome::Read(probed)) = probed.map(|file| file.outcome) {
        return Ok(Some(probed.config));
    }
    let finding = rejection_finding(&dev_file, Some(&dev_file));
    eprintln!("ds: error: {}", finding.message);
    Ok(None)
}

/// Removes the container, anonymous volumes and named volumes of one service,
/// then starts it again.
pub fn reset_service(
    runner: &dyn ComposeRunner,
    target: &ComposeTarget,
    service: &str,
    plan: &ServiceReset,
) -> Result<u8, ToolError> {
    if !is_model_isolated(runner, target)? {
        return Ok(exit_code::ERROR);
    }
    if plan.has_bind_mounts {
        eprintln!("ds: warning: bind mounts of {service} are not reset");
    }
    let remove_message = format!(
        "ds: error: the container of {service} was not removed; see the Compose output above"
    );
    if checked_step(runner.remove_service(target, service), &remove_message)?.is_none() {
        return Ok(exit_code::ERROR);
    }
    let Some(names) = find_volume_names(runner, target, plan)? else {
        return Ok(exit_code::ERROR);
    };
    let volumes_message = format!("ds: error: the volumes of {service} were not deleted");
    if checked_step(runner.remove_volumes(&names), &volumes_message)?.is_none() {
        return Ok(exit_code::ERROR);
    }
    let up_message =
        format!("ds: error: {service} did not start again; see the Compose output above");
    let services = [service.to_owned()];
    if checked_step(runner.up(target, &services), &up_message)?.is_none() {
        return Ok(exit_code::ERROR);
    }
    Ok(exit_code::SUCCESS)
}

fn find_volume_names(
    runner: &dyn ComposeRunner,
    target: &ComposeTarget,
    plan: &ServiceReset,
) -> Result<Option<Vec<String>>, ToolError> {
    let mut names = Vec::new();
    for key in &plan.volume_keys {
        let message = format!("ds: error: the volumes of {key} could not be listed");
        let Some(found) = checked_step(
            runner.project_volumes(&target.project_name, Some(key)),
            &message,
        )?
        else {
            return Ok(None);
        };
        names.extend(found);
    }
    Ok(Some(names))
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;
    use std::rc::Rc;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::app_unit::testing::FakeUnits;
    use crate::compose::runner::testing::FakeComposeRunner;

    const INSTANCE: &str = "app-3f2a";
    const UNIT: &str = "devslot-app-app-3f2a.service";
    const NEIGHBOUR_UNIT: &str = "devslot-app-app-9c1d.service";

    fn target() -> ComposeTarget {
        ComposeTarget {
            project_name: "app-3f2a".to_owned(),
            files: vec![PathBuf::from("/work/app/dev.compose.yml")],
            working_directory: PathBuf::from("/work/app"),
            environment: vec![],
        }
    }

    fn commands(runner: &FakeComposeRunner) -> Vec<&'static str> {
        runner.calls().iter().map(|call| call.command).collect()
    }

    /// How a reset of the whole instance went.
    struct Reset {
        code: u8,
        starts: u32,
        commands_before_start: Vec<&'static str>,
    }

    fn reset_with(
        runner: &FakeComposeRunner,
        units: &FakeUnits,
        has_run_key: bool,
        start_code: u8,
    ) -> Reset {
        let starts = Cell::new(0);
        let commands_before_start = RefCell::new(Vec::new());
        let start = || {
            starts.set(starts.get() + 1);
            commands_before_start.replace(commands(runner));
            Ok(start_code)
        };
        let app = ResetApp {
            units,
            instance_name: INSTANCE,
            is_caller: false,
            has_run_key,
            start: &start,
        };
        let code = reset_everything(runner, &target(), true, &app, &|| 0).unwrap();
        Reset {
            code,
            starts: starts.get(),
            commands_before_start: commands_before_start.into_inner(),
        }
    }

    fn stops(units: &FakeUnits) -> Vec<String> {
        units
            .calls()
            .into_iter()
            .filter(|call| call.starts_with("stop"))
            .collect()
    }

    fn postgres_plan() -> ServiceReset {
        ServiceReset {
            volume_keys: vec!["postgres-volume".to_owned()],
            has_bind_mounts: false,
        }
    }

    #[test]
    fn should_stop_the_app_before_deleting_and_start_it_after_the_services_when_it_runs() {
        let runner = Rc::new(FakeComposeRunner::default());
        let commands_at_stop = Rc::new(RefCell::new(Vec::new()));
        let (seen, observed) = (Rc::clone(&commands_at_stop), Rc::clone(&runner));
        let units = FakeUnits::default()
            .with_running(UNIT)
            .observing_stops(move || {
                seen.replace(commands(&observed));
            });

        let reset = reset_with(&runner, &units, true, 0);

        assert_eq!((reset.code, reset.starts), (0, 1));
        assert_eq!(*commands_at_stop.borrow(), ["config"]);
        assert_eq!(
            reset.commands_before_start,
            ["config", "docker ps", "volume ls", "network ls", "up"]
        );
        assert_eq!(stops(&units), [format!("stop {UNIT}")]);
    }

    #[test]
    fn should_neither_stop_nor_start_the_app_when_it_was_not_running() {
        for units in [FakeUnits::default(), FakeUnits::default().with_failed(UNIT)] {
            let runner = FakeComposeRunner::default();

            let reset = reset_with(&runner, &units, true, 0);

            assert_eq!((reset.code, reset.starts), (0, 0));
            assert_eq!(stops(&units), Vec::<String>::new());
        }
    }

    #[test]
    fn should_leave_the_app_of_a_neighbour_running_when_resetting() {
        let runner = FakeComposeRunner::default();
        let units = FakeUnits::default()
            .with_running(UNIT)
            .with_running(NEIGHBOUR_UNIT);

        reset_with(&runner, &units, true, 0);

        assert!(units.holds(NEIGHBOUR_UNIT));
        assert_eq!(stops(&units), [format!("stop {UNIT}")]);
        assert!(runner.calls().iter().all(|call| call.project == INSTANCE));
    }

    #[test]
    fn should_delete_nothing_and_exit_1_when_the_app_does_not_stop() {
        let runner = FakeComposeRunner::default();
        let units = FakeUnits::default().with_running(UNIT).with_failing_stop();

        let reset = reset_with(&runner, &units, true, 0);

        assert_eq!((reset.code, reset.starts), (1, 0));
        assert_eq!(commands(&runner), ["config"]);
    }

    #[test]
    fn should_stop_and_delete_nothing_when_the_app_itself_runs_the_reset() {
        let runner = FakeComposeRunner::default();
        let units = FakeUnits::default().with_running(UNIT);
        let app = ResetApp {
            units: &units,
            instance_name: INSTANCE,
            is_caller: true,
            has_run_key: true,
            start: &|| Ok(exit_code::SUCCESS),
        };

        let code = reset_everything(&runner, &target(), true, &app, &|| 0).unwrap();

        assert_eq!(code, exit_code::ERROR);
        assert_eq!(stops(&units), Vec::<String>::new());
        assert!(!commands(&runner).contains(&"up"));
    }

    #[test]
    fn should_leave_the_app_stopped_and_exit_1_when_deleting_or_starting_the_services_fails() {
        for failing in ["volume ls", "up"] {
            let runner = FakeComposeRunner::default().with_failing_commands(vec![failing]);
            let units = FakeUnits::default().with_running(UNIT);

            let reset = reset_with(&runner, &units, true, 0);

            assert_eq!((reset.code, reset.starts), (1, 0), "{failing}");
        }
    }

    #[test]
    fn should_leave_the_app_stopped_when_a_shared_database_is_not_reset() {
        let runner = FakeComposeRunner::default();
        let units = FakeUnits::default().with_running(UNIT);
        let starts = Cell::new(0);
        let start = || {
            starts.set(starts.get() + 1);
            Ok(0)
        };
        let app = ResetApp {
            units: &units,
            instance_name: INSTANCE,
            is_caller: false,
            has_run_key: true,
            start: &start,
        };

        let code = reset_everything(&runner, &target(), true, &app, &|| 1).unwrap();

        assert_eq!((code, starts.get()), (1, 0));
    }

    #[test]
    fn should_exit_6_when_only_starting_the_app_again_fails() {
        let runner = FakeComposeRunner::default();
        let units = FakeUnits::default().with_running(UNIT);

        let reset = reset_with(&runner, &units, true, exit_code::ERROR);

        assert_eq!((reset.code, reset.starts), (exit_code::APP_FAILED, 1));
    }

    #[test]
    fn should_stop_the_app_without_starting_it_and_exit_6_when_the_run_key_is_gone() {
        let runner = FakeComposeRunner::default();
        let units = FakeUnits::default().with_running(UNIT);

        let reset = reset_with(&runner, &units, false, 0);

        assert_eq!((reset.code, reset.starts), (exit_code::APP_FAILED, 0));
        assert_eq!(stops(&units), [format!("stop {UNIT}")]);
    }

    #[test]
    fn should_reset_without_touching_the_app_when_systemd_cannot_be_reached() {
        let runner = FakeComposeRunner::default();
        let units = FakeUnits::unreachable().with_running(UNIT);

        let reset = reset_with(&runner, &units, true, 0);

        assert_eq!((reset.code, reset.starts), (0, 0));
        assert_eq!(stops(&units), Vec::<String>::new());
        assert!(commands(&runner).contains(&"up"));
    }

    #[test]
    fn should_not_call_compose_when_there_is_no_compose_file() {
        let runner = FakeComposeRunner::default();
        let units = FakeUnits::default();
        let app = ResetApp {
            units: &units,
            instance_name: INSTANCE,
            is_caller: false,
            has_run_key: false,
            start: &|| Ok(0),
        };

        reset_everything(&runner, &target(), false, &app, &|| 0).unwrap();

        assert_eq!(commands(&runner), ["docker ps", "volume ls", "network ls"]);
    }

    #[test]
    fn should_remove_the_container_then_the_volumes_then_start_only_the_service() {
        let runner =
            FakeComposeRunner::default().with_volumes(vec!["app-3f2a_postgres-volume".to_owned()]);

        let code = reset_service(&runner, &target(), "postgres", &postgres_plan()).unwrap();

        let calls = runner.calls();
        assert_eq!(code, 0);
        assert_eq!(
            calls.iter().map(|call| call.command).collect::<Vec<_>>(),
            ["config", "rm", "volume ls", "volume rm", "up"]
        );
        assert_eq!(calls[2].services, ["postgres-volume"]);
        assert_eq!(calls[3].services, ["app-3f2a_postgres-volume"]);
        assert_eq!(calls[4].services, ["postgres"]);
    }

    #[test]
    fn should_not_call_volume_rm_when_no_volume_carries_the_label() {
        let runner = FakeComposeRunner::default();

        reset_service(&runner, &target(), "postgres", &postgres_plan()).unwrap();

        assert_eq!(commands(&runner), ["config", "rm", "volume ls", "up"]);
    }

    #[test]
    fn should_delete_nothing_when_the_resolved_model_is_not_isolated() {
        let runner = FakeComposeRunner::default()
            .with_model(r#"{"volumes":{"data":{"name":"victim_pgdata"}}}"#);

        let units = FakeUnits::default().with_running(UNIT);

        let everything = reset_with(&runner, &units, true, 0);
        let one = reset_service(&runner, &target(), "postgres", &postgres_plan()).unwrap();

        assert_eq!((everything.code, one), (1, 1));
        assert_eq!(commands(&runner), ["config", "config"]);
        assert_eq!(stops(&units), Vec::<String>::new());
    }

    #[test]
    fn should_not_start_the_service_when_removing_its_container_fails() {
        let runner = FakeComposeRunner::default().with_failing_commands(vec!["rm"]);

        let code = reset_service(&runner, &target(), "postgres", &postgres_plan()).unwrap();

        assert_eq!(code, 1);
        assert_eq!(commands(&runner), ["config", "rm"]);
    }
}
