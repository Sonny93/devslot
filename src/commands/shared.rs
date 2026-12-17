//! `ds psql` and `ds shared`: reach the database of this instance on a shared
//! server, and look after the servers themselves.

use std::time::Duration;

use crate::cli::confirm::{ConfirmationPolicy, exit_code_unless_confirmed};
use crate::cli::exit_code;
use crate::commands::machine::{Machine, locate_checkout};
use crate::error::ToolError;
use crate::global_config::SlotGeometry;
use crate::port_probe::SystemPortProbe;
use crate::shared::docker::DockerCli;
use crate::shared::lifecycle::{Lifecycle, SERVER_LOCK_TIMEOUT};

const READY_TIMEOUT: Duration = Duration::from_secs(90);
const NOT_REGISTERED_MESSAGE: &str = "ds: error: this checkout is not registered";
const RESET_COMMAND_NAME: &str = "ds shared reset";

fn with_lifecycle<T>(
    machine: &Machine,
    action: impl FnOnce(&Lifecycle<'_>) -> Result<T, ToolError>,
) -> Result<T, ToolError> {
    let docker = DockerCli::from_environment();
    action(&Lifecycle {
        store: &machine.store,
        paths: &machine.paths,
        slots: SlotGeometry::default(),
        docker: &docker,
        probe: &SystemPortProbe,
        ready_timeout: READY_TIMEOUT,
        lock_timeout: SERVER_LOCK_TIMEOUT,
    })
}

/// Opens `psql` on the database of this checkout's instance.
pub fn run_psql(service: Option<&str>) -> Result<u8, ToolError> {
    let checkout = locate_checkout()?;
    let machine = Machine::from_process()?;
    let registry = machine.store.read()?;
    let Some(instance) = registry.find(&checkout.root) else {
        eprintln!("{NOT_REGISTERED_MESSAGE}");
        return Ok(exit_code::ERROR);
    };
    with_lifecycle(&machine, |lifecycle| {
        Ok(lifecycle.open_shell(instance, service)?)
    })
}

/// Restarts the container of the shared server `name`.
pub fn run_shared_restart(name: &str) -> Result<u8, ToolError> {
    let machine = Machine::from_process()?;
    with_lifecycle(&machine, |lifecycle| Ok(lifecycle.restart_server(name)?))?;
    eprintln!("ds: the shared server {name} was restarted");
    Ok(exit_code::SUCCESS)
}

/// Recreates the empty database of every instance that uses the server.
pub fn run_shared_reset(name: &str, policy: ConfirmationPolicy) -> Result<u8, ToolError> {
    let machine = Machine::from_process()?;
    let registry = machine.store.read()?;
    let users: Vec<String> = registry
        .users_of_server(name)
        .map(|user| user.name.clone())
        .collect();
    let prompt = format!(
        "Empty the databases of {} on the shared server {name}? [y/N] ",
        if users.is_empty() {
            "no instance".to_owned()
        } else {
            users.join(", ")
        }
    );
    if let Some(code) = exit_code_unless_confirmed(RESET_COMMAND_NAME, policy, &prompt) {
        return Ok(code);
    }
    let count = with_lifecycle(&machine, |lifecycle| Ok(lifecycle.reset_server(name)?))?;
    eprintln!("ds: {count} database(s) on {name} are empty again");
    Ok(exit_code::SUCCESS)
}
