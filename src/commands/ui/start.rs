//! `ds ui start`: start the server in its own systemd user unit and print the
//! address, or say that it already runs.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::app_unit::{
    PathSources, ServiceSpec, StartOutcome, SystemdUserManager, UnitManager,
    mise_data_directory_from_environment,
};
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::error::ToolError;
use crate::global_config::GlobalConfig;
use crate::instance_processes::is_listening;
use crate::ui_server::record::{ServerRecord, read_record};
use crate::ui_unit;

use super::UiContext;
use super::status::{actions_text, is_running, running_details};

const WAIT_FOR_PORT: Duration = Duration::from_secs(3);
const POLL_INTERVAL: Duration = Duration::from_millis(100);
const FORWARDED_VARIABLES: [&str; 8] = [
    "XDG_CONFIG_HOME",
    "XDG_STATE_HOME",
    "DEVSLOT_DOCKER",
    "DOCKER_HOST",
    "DOCKER_CONTEXT",
    "DEVSLOT_SYSTEMD_RUN",
    "DEVSLOT_SYSTEMCTL",
    "DEVSLOT_JOURNALCTL",
];
const UNIT_DESCRIPTION: &str = "devslot web interface";
const RESTART_COMMAND: &str = "ds ui stop && ds ui start";
const NO_SERVICE_MANAGER_MESSAGE: &str = "ds: error: the systemd user manager cannot be reached from this process, so the web interface cannot be started";

/// Starts the server when it does not run.
pub fn run_ui_start(context: &UiContext) -> Result<u8, ToolError> {
    let manager = SystemdUserManager::new();
    if !manager.is_reachable() {
        eprintln!("{NO_SERVICE_MANAGER_MESSAGE}");
        return Ok(exit_code::NO_SERVICE_MANAGER);
    }
    let is_already_running =
        running_details(&manager, &context.unit).is_some_and(|details| is_running(&details));
    if is_already_running {
        return report_running_server(context);
    }
    if is_port_of_the_real_server(context) {
        eprintln!(
            "ds: error: this state folder is not the default one but port {} is the port of the real server; set [ui] port in its configuration",
            context.port
        );
        return Ok(exit_code::ERROR);
    }
    if is_listening(context.port) {
        eprintln!(
            "ds: error: another program already listens on port {}; set [ui] port in the global configuration",
            context.port
        );
        return Ok(exit_code::PORT_BUSY);
    }
    start_unit(context, &manager)
}

fn is_port_of_the_real_server(context: &UiContext) -> bool {
    !ui_unit::is_default_state_directory(context.paths.state_directory())
        && context.port == ui_unit::default_port()
}

fn report_running_server(context: &UiContext) -> Result<u8, ToolError> {
    let mut text = String::from("the web interface server already runs\n");
    text.push_str(&context.address_lines());
    if is_another_setup(context) {
        let _ = writeln!(
            text,
            "it was started by another build of ds or with other folders; to use this one, run: {RESTART_COMMAND}"
        );
    }
    text.push_str(&actions_text(context));
    write_stdout(&text)?;
    Ok(exit_code::SUCCESS)
}

fn is_another_setup(context: &UiContext) -> bool {
    let Some(running) = read_record(&context.state_directory()) else {
        return true;
    };
    ServerRecord::of_this_process(
        &context.paths.config_file,
        &context.state_directory(),
        context.port,
    )
    .map_or(true, |own| !running.is_same_setup(&own))
}

fn start_unit(context: &UiContext, manager: &SystemdUserManager) -> Result<u8, ToolError> {
    let spec = ServiceSpec {
        unit: context.unit.clone(),
        description: UNIT_DESCRIPTION.to_owned(),
        command: server_command()?,
        environment: unit_environment(manager, &context.paths.config_file),
    };
    match manager.start_service(&spec) {
        Ok(StartOutcome::Started) => wait_for_server(context),
        Ok(StartOutcome::AlreadyLoaded) => report_running_server(context),
        Err(error) => {
            eprintln!("ds: error: cannot start the web interface server: {error}");
            Ok(exit_code::TOOL_FAILURE)
        }
    }
}

fn server_command() -> Result<Vec<String>, ToolError> {
    let program = std::env::current_exe().map_err(ToolError::CurrentExecutable)?;
    Ok(vec![
        program.display().to_string(),
        "internal".to_owned(),
        "ui-serve".to_owned(),
    ])
}

fn unit_environment(manager: &dyn UnitManager, config_file: &Path) -> Vec<(String, String)> {
    let mut environment: Vec<(String, String)> = FORWARDED_VARIABLES
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), std::env::var(name).ok()?)))
        .collect();
    environment.push(("PATH".to_owned(), server_path(manager, config_file)));
    environment
}

fn server_path(manager: &dyn UnitManager, config_file: &Path) -> String {
    let global = GlobalConfig::load(config_file).unwrap_or_default();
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

fn wait_for_server(context: &UiContext) -> Result<u8, ToolError> {
    let deadline = Instant::now() + WAIT_FOR_PORT;
    while Instant::now() < deadline {
        if is_listening(context.port) {
            write_stdout(&format!(
                "the web interface server runs\n{}",
                context.address_lines()
            ))?;
            return Ok(exit_code::SUCCESS);
        }
        std::thread::sleep(POLL_INTERVAL);
    }
    eprintln!(
        "ds: error: the web interface server did not listen on port {} within {} seconds; see: journalctl --user -u {}",
        context.port,
        WAIT_FOR_PORT.as_secs(),
        context.unit
    );
    Ok(exit_code::TOOL_FAILURE)
}
