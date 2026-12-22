//! `ds up`: register the checkout if needed, start the compose services, then
//! start the `run` command of `devslot.toml` as a systemd user unit and return,
//! unless `--no-run` asks for the services only.

use std::path::{Path, PathBuf};

use crate::allocation::PortProbe;
use crate::app_unit::{
    PathSources, SystemdUserManager, UnitManager, UnitSpec, fingerprint_of,
    mise_data_directory_from_environment, unit_name,
};
use crate::checkout::Checkout;
use crate::cli::args::UpArguments;
use crate::cli::exit_code;
use crate::cli::style::{ColorChoice, Style};
use crate::commands::app_launch::{AppLaunch, SystemListeningPorts, Waiting, launch_app};
use crate::commands::docker_step::checked_step;
use crate::commands::isolation_gate::is_model_isolated;
use crate::commands::machine::{
    InstanceContext, Machine, Target, load_instance_context, resolve_target,
};
use crate::commands::registering::{announce, register_checkout, registration_or_exit_code};
use crate::commands::shared_step::prepare_shared;
use crate::compose::runner::{ComposeRunner, ComposeTarget, DockerRunner};
use crate::discovery::PortKind;
use crate::effective_port::{EffectivePort, effective_ports};
use crate::error::ToolError;
use crate::global_config::GlobalConfig;
use crate::kept_worktrees;
use crate::port_check::busy_ports;
use crate::port_probe::SystemPortProbe;
use crate::project_config::EnvSetting;
use crate::registration::Intent;
use crate::registry::record::InstanceRecord;
use crate::session_leases;

const REFUSAL_CLOSING_LINE: &str = "ds up does not start the services until the errors are fixed";
const NOTHING_TO_START_MESSAGE: &str =
    "ds: nothing to start: no compose file and no run key; ds doctor reviews the project";
const DEFAULT_RUN_ORIGIN: &str = "devslot.toml";
const NO_SERVICE_MANAGER_MESSAGE: &str = "ds: error: the systemd user manager cannot be reached from this process, so the app cannot be started; nothing was started. ds up --no-run starts the services only";
const REGISTRY_LOCATION_VARIABLES: [&str; 2] = ["XDG_CONFIG_HOME", "XDG_STATE_HOME"];
const LINGER_DIRECTORY: &str = "/var/lib/systemd/linger";
const LINGER_WARNING: &str = "ds: warning: user lingering is off: the app stops when your last login session ends; loginctl enable-linger keeps it running";

/// How starting the services ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpOutcome {
    /// Compose started the services and they are healthy.
    Started,
    /// The checkout has no compose file: there was nothing to start.
    NoComposeFile,
    /// The resolved model is not isolated per instance; nothing was started.
    NotIsolated,
    /// A port of the instance is used by another program; nothing was started.
    PortsBusy,
    /// Compose ran and failed.
    Failed,
}

/// What starting the services needs to know about the instance.
pub struct UpPlan<'a> {
    /// The registered instance.
    pub instance: &'a InstanceRecord,
    /// The compose project to start.
    pub target: &'a ComposeTarget,
    /// Whether the checkout has a dev compose file.
    pub has_compose_file: bool,
    /// Whether an app is run after the services, so its web ports matter too.
    pub runs_app: bool,
    /// The `[env]` settings, some of which may force a port.
    pub env_settings: &'a [EnvSetting],
}

/// Registers the checkout, starts its services, then runs the app.
pub fn run_up(color: ColorChoice, arguments: &UpArguments) -> Result<u8, ToolError> {
    match resolve_target(arguments.target.instance.as_deref())? {
        Target::Checkout(checkout) => up_checkout(color, arguments, &checkout),
        Target::Refused(code) => Ok(code),
    }
}

/// Registers `checkout`, starts its services, then runs the app.
pub fn up_checkout(
    color: ColorChoice,
    arguments: &UpArguments,
    checkout: &Checkout,
) -> Result<u8, ToolError> {
    let machine = Machine::from_process()?;
    let global = GlobalConfig::load(&machine.paths.config_file)?;
    let outcome = register_checkout(checkout, &machine, &global, Intent::Explicit)?;
    let style = Style::for_stderr(color);
    let registration =
        match registration_or_exit_code(outcome, &machine, style, REFUSAL_CLOSING_LINE) {
            Ok(registration) => registration,
            Err(code) => return Ok(code),
        };
    announce(&registration, style);
    session_leases::record_current_session(machine.paths.state_directory(), checkout);
    kept_worktrees::forget_worktree(machine.paths.state_directory(), &checkout.root);
    let instance = prepare_shared(checkout, &machine, &global, registration.instance.clone())?;
    let context = load_instance_context(checkout, &instance)?;
    let manager = SystemdUserManager::new();
    let wants_app = runs_app(&context, arguments);
    if wants_app && !manager.is_reachable() {
        eprintln!("{NO_SERVICE_MANAGER_MESSAGE}");
        return Ok(exit_code::NO_SERVICE_MANAGER);
    }
    let is_app_running = wants_app && manager.state(&unit_name(&instance.name))?.is_running();
    let plan = UpPlan {
        instance: &instance,
        target: &context.target,
        has_compose_file: context.has_compose_file,
        runs_app: wants_app && !is_app_running,
        env_settings: &context.config.env,
    };
    let outcome = start_services(&DockerRunner::from_environment(), &SystemPortProbe, &plan)?;
    if outcome == UpOutcome::PortsBusy {
        return Ok(exit_code::PORT_BUSY);
    }
    if matches!(outcome, UpOutcome::Failed | UpOutcome::NotIsolated) {
        return Ok(exit_code::ERROR);
    }
    if !wants_app {
        report_services(&instance, outcome);
        report_nothing_to_start(&context, outcome);
        return Ok(exit_code::SUCCESS);
    }
    start_app(
        &manager,
        &AppSetup {
            checkout_root: &checkout.root,
            instance: &instance,
            context: &context,
            global: &global,
            state_directory: machine.paths.state_directory(),
            is_wait_skipped: arguments.no_wait,
        },
    )
}

fn runs_app(context: &InstanceContext, arguments: &UpArguments) -> bool {
    !arguments.no_run && context.config.run.is_some()
}

fn report_services(instance: &InstanceRecord, outcome: UpOutcome) {
    if outcome == UpOutcome::Started {
        eprintln!("ds: the services of {} are up", instance.name);
    }
}

fn report_nothing_to_start(context: &InstanceContext, outcome: UpOutcome) {
    if outcome == UpOutcome::NoComposeFile && context.config.run.is_none() {
        eprintln!("{NOTHING_TO_START_MESSAGE}");
    }
}

/// What starting the app of an instance needs.
pub struct AppSetup<'a> {
    /// The root of the checkout.
    pub checkout_root: &'a Path,
    /// The registered instance.
    pub instance: &'a InstanceRecord,
    /// The configuration and environment of the instance.
    pub context: &'a InstanceContext,
    /// The global config.
    pub global: &'a GlobalConfig,
    /// Where devslot keeps its state.
    pub state_directory: &'a Path,
    /// Whether `--no-wait` was given.
    pub is_wait_skipped: bool,
}

/// Starts the `run` key of the instance as a systemd user unit and waits for it.
pub fn start_app(manager: &dyn UnitManager, setup: &AppSetup<'_>) -> Result<u8, ToolError> {
    let Some(run) = setup.context.config.run.as_deref() else {
        return Ok(exit_code::SUCCESS);
    };
    let spec = unit_spec(manager, setup)?;
    let fingerprint = fingerprint_of(
        run,
        setup
            .context
            .environment
            .variables
            .iter()
            .map(|variable| (variable.name.as_str(), variable.value.as_str())),
    );
    let app = AppLaunch {
        spec,
        run,
        run_origin: setup
            .context
            .config
            .run_origin
            .unwrap_or(DEFAULT_RUN_ORIGIN),
        web_port: web_port_of(setup),
        memory_max_total: &setup.global.app.memory_max_total,
        fingerprint: &fingerprint,
        state_directory: setup.state_directory,
        is_wait_skipped: setup.is_wait_skipped,
    };
    let code = launch_app(manager, &SystemListeningPorts, Waiting::default(), &app)?;
    if code == exit_code::SUCCESS && !is_linger_enabled() {
        eprintln!("{LINGER_WARNING}");
    }
    Ok(code)
}

fn unit_spec(manager: &dyn UnitManager, setup: &AppSetup<'_>) -> Result<UnitSpec, ToolError> {
    let memory_max = setup
        .context
        .config
        .app_memory_max
        .clone()
        .unwrap_or_else(|| setup.global.app.memory_max.clone());
    Ok(UnitSpec {
        unit: unit_name(&setup.instance.name),
        instance: setup.instance.name.clone(),
        executable: std::env::current_exe().map_err(ToolError::CurrentExecutable)?,
        working_directory: setup.checkout_root.to_path_buf(),
        memory_max,
        path: app_path(manager, setup.global),
        registry_locations: registry_locations_of_process(),
    })
}

fn registry_locations_of_process() -> Vec<(String, String)> {
    REGISTRY_LOCATION_VARIABLES
        .iter()
        .filter_map(|name| {
            let value = std::env::var(name).ok()?;
            Some(((*name).to_owned(), value))
        })
        .collect()
}

fn web_port_of(setup: &AppSetup<'_>) -> Option<u16> {
    let variable = setup.context.config.web_port.as_deref()?;
    effective_ports(setup.instance, &setup.context.config.env)
        .into_iter()
        .find(|port| port.variable == variable)
        .map(|port| port.port)
}

fn app_path(manager: &dyn UnitManager, global: &GlobalConfig) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mise_data_directory = mise_data_directory_from_environment();
    let manager_path = manager.manager_path();
    PathSources {
        configured: global.app.path.as_deref(),
        home: home.as_deref(),
        mise_data_directory: mise_data_directory.as_deref(),
        manager_path: manager_path.as_deref(),
    }
    .resolve(Path::is_dir)
}

fn is_linger_enabled() -> bool {
    let Some(user) = std::env::var_os("USER").or_else(|| std::env::var_os("LOGNAME")) else {
        return true;
    };
    Path::new(LINGER_DIRECTORY).join(user).exists()
}

/// Checks the ports, then starts the services of the instance.
pub fn start_services(
    runner: &dyn ComposeRunner,
    probe: &dyn PortProbe,
    plan: &UpPlan<'_>,
) -> Result<UpOutcome, ToolError> {
    if !plan.has_compose_file {
        if reports_busy_ports(plan, &web_ports_of_plan(plan), &[], probe) {
            return Ok(UpOutcome::PortsBusy);
        }
        eprintln!("ds: no compose file: no service to start");
        return Ok(UpOutcome::NoComposeFile);
    }
    if !is_model_isolated(runner, plan.target)? {
        return Ok(UpOutcome::NotIsolated);
    }
    let own_ports = own_published_ports(runner, plan.target);
    let ports = effective_ports(plan.instance, plan.env_settings);
    if reports_busy_ports(plan, &ports, &own_ports, probe) {
        return Ok(UpOutcome::PortsBusy);
    }
    let message = format!(
        "ds: error: the services of {} did not start or did not become healthy; see the Compose output above",
        plan.instance.name
    );
    match checked_step(runner.up(plan.target, &[]), &message)? {
        Some(()) => Ok(UpOutcome::Started),
        None => Ok(UpOutcome::Failed),
    }
}

/// Without compose nothing binds the service ports an earlier compose left in
/// the entry, and its containers may still hold them.
fn web_ports_of_plan(plan: &UpPlan<'_>) -> Vec<EffectivePort> {
    let mut ports = effective_ports(plan.instance, plan.env_settings);
    ports.retain(|port| port.detail.kind == PortKind::Web);
    ports
}

fn reports_busy_ports(
    plan: &UpPlan<'_>,
    ports: &[EffectivePort],
    own_ports: &[u16],
    probe: &dyn PortProbe,
) -> bool {
    let busy = busy_ports(ports, plan.runs_app, own_ports, probe);
    for port in &busy {
        eprintln!("{}", port.message());
    }
    !busy.is_empty()
}

pub(super) fn own_published_ports(runner: &dyn ComposeRunner, target: &ComposeTarget) -> Vec<u16> {
    runner.containers(target).map_or_default(|containers| {
        containers
            .into_iter()
            .flat_map(|container| container.published_ports)
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::compose::runner::ContainerState;
    use crate::compose::runner::testing::FakeComposeRunner;
    use crate::discovery::PortKind;
    use crate::port_range::PortRange;
    use crate::registry::record::{AssignedPort, PortDetail};

    struct BusyAt(Vec<u16>);

    impl PortProbe for BusyAt {
        fn is_free(&self, port: u16) -> bool {
            !self.0.contains(&port)
        }
    }

    fn instance() -> InstanceRecord {
        InstanceRecord {
            path: PathBuf::from("/work/app"),
            name: "app-3f2a".to_owned(),
            slot: 1,
            range: PortRange {
                first: 20050,
                last: 20099,
            },
            ports: vec![
                AssignedPort {
                    variable: "PORT".to_owned(),
                    port: 20050,
                    detail: PortDetail {
                        kind: PortKind::Web,
                        service: None,
                        target: None,
                        default: None,
                    },
                },
                AssignedPort {
                    variable: "DB_PORT".to_owned(),
                    port: 20051,
                    detail: PortDetail {
                        kind: PortKind::Service,
                        service: Some("postgres".to_owned()),
                        target: Some(5432),
                        default: None,
                    },
                },
            ],
            host: "app.localhost".to_owned(),
            web_port_variable: None,
            origin: None,
            services: None,
            shared: Vec::new(),
            is_host_unsaved: false,
            note: crate::worktree_note::WorktreeNote::default(),
        }
    }

    fn target() -> ComposeTarget {
        ComposeTarget {
            project_name: "app-3f2a".to_owned(),
            files: vec![PathBuf::from("/work/app/dev.compose.yml")],
            working_directory: PathBuf::from("/work/app"),
            environment: vec![],
        }
    }

    fn start(
        runner: &FakeComposeRunner,
        busy: Vec<u16>,
        has_compose_file: bool,
        runs_app: bool,
    ) -> UpOutcome {
        let instance = instance();
        let target = target();
        start_services(
            runner,
            &BusyAt(busy),
            &UpPlan {
                instance: &instance,
                target: &target,
                has_compose_file,
                runs_app,
                env_settings: &[],
            },
        )
        .unwrap()
    }

    fn commands(runner: &FakeComposeRunner) -> Vec<&'static str> {
        runner.calls().iter().map(|call| call.command).collect()
    }

    #[test]
    fn should_start_the_services_after_looking_at_the_own_containers_when_every_port_is_free() {
        let runner = FakeComposeRunner::default();

        let outcome = start(&runner, vec![], true, false);

        assert_eq!(outcome, UpOutcome::Started);
        assert_eq!(commands(&runner), ["config", "ps", "up"]);
    }

    #[test]
    fn should_not_start_anything_when_a_service_port_is_used_by_another_program() {
        let runner = FakeComposeRunner::default();

        let outcome = start(&runner, vec![20051], true, false);

        assert_eq!(outcome, UpOutcome::PortsBusy);
        assert_eq!(commands(&runner), ["config", "ps"]);
    }

    #[test]
    fn should_ignore_a_busy_web_port_when_no_app_runs_after_the_services() {
        let runner = FakeComposeRunner::default();

        assert_eq!(start(&runner, vec![20050], true, false), UpOutcome::Started);
    }

    #[test]
    fn should_refuse_a_busy_web_port_when_an_app_runs_after_the_services() {
        let runner = FakeComposeRunner::default();

        assert_eq!(
            start(&runner, vec![20050], true, true),
            UpOutcome::PortsBusy
        );
    }

    #[test]
    fn should_accept_a_busy_port_that_a_container_of_the_instance_publishes() {
        let runner = FakeComposeRunner::default().with_containers(vec![ContainerState {
            service: "postgres".to_owned(),
            state: "running".to_owned(),
            published_ports: vec![20051],
        }]);

        assert_eq!(start(&runner, vec![20051], true, false), UpOutcome::Started);
    }

    #[test]
    fn should_check_the_ports_with_an_empty_set_when_listing_the_containers_fails() {
        let runner = FakeComposeRunner::default().with_failing_commands(vec!["ps"]);

        assert_eq!(
            start(&runner, vec![20051], true, false),
            UpOutcome::PortsBusy
        );
    }

    #[test]
    fn should_report_a_failure_when_compose_up_fails() {
        let runner = FakeComposeRunner::default().with_failing_commands(vec!["up"]);

        assert_eq!(start(&runner, vec![], true, false), UpOutcome::Failed);
    }

    #[test]
    fn should_start_nothing_when_the_resolved_model_is_not_isolated() {
        let runner = FakeComposeRunner::default()
            .with_model(r#"{"volumes":{"data":{"name":"victim_pgdata"}}}"#);

        let outcome = start(&runner, vec![], true, false);

        assert_eq!(outcome, UpOutcome::NotIsolated);
        assert_eq!(commands(&runner), ["config"]);
    }

    #[test]
    fn should_report_a_busy_web_port_when_an_app_runs_without_compose() {
        let runner = FakeComposeRunner::default();

        let outcome = start(&runner, vec![20050], false, true);

        assert_eq!(outcome, UpOutcome::PortsBusy);
        assert_eq!(runner.calls(), vec![]);
    }

    #[test]
    fn should_ignore_a_busy_service_port_when_there_is_no_compose_file() {
        let runner = FakeComposeRunner::default();

        let outcome = start(&runner, vec![20051], false, true);

        assert_eq!(outcome, UpOutcome::NoComposeFile);
    }

    #[test]
    fn should_make_no_docker_call_when_there_is_no_compose_file() {
        let runner = FakeComposeRunner::default();

        let outcome = start(&runner, vec![], false, true);

        assert_eq!(outcome, UpOutcome::NoComposeFile);
        assert_eq!(runner.calls(), vec![]);
    }
}
