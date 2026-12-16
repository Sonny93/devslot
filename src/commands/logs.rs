//! `ds logs`: print the output of the app of this checkout's instance, which
//! the journal of its systemd unit holds. devslot prints nothing itself: it
//! replaces itself with `journalctl`, so its exit code and its `-f` are the
//! ones of `journalctl`.

use std::os::unix::process::CommandExt;

use crate::app_unit::{DEFAULT_LOG_LINES, SystemdUserManager, unit_name};
use crate::cli::args::LogsArguments;
use crate::cli::exit_code;
use crate::commands::machine::{Machine, find_instance_by_name, locate_checkout};
use crate::error::ToolError;
use crate::registry::record::{InstanceRecord, Registry};

const NOT_REGISTERED_MESSAGE: &str = "ds: error: this checkout is not registered; no app to read";

fn find_current_instance(registry: &Registry) -> Result<InstanceRecord, u8> {
    let checkout = locate_checkout().map_err(|error| {
        eprintln!("ds: error: {error}");
        exit_code::TOOL_FAILURE
    })?;
    registry.find(&checkout.root).cloned().ok_or_else(|| {
        eprintln!("{NOT_REGISTERED_MESSAGE}");
        exit_code::ERROR
    })
}

/// Replaces this process with `journalctl` on the unit of the instance.
/// Returns only when it could not be started, or the checkout is unknown.
pub fn run_logs(arguments: &LogsArguments) -> Result<u8, ToolError> {
    let machine = Machine::from_process()?;
    let registry = machine.store.read()?;
    let found = match arguments.target.instance.as_deref() {
        Some(name) => find_instance_by_name(&registry, name),
        None => find_current_instance(&registry),
    };
    let instance = match found {
        Ok(instance) => instance,
        Err(code) => return Ok(code),
    };
    let lines = arguments.lines.unwrap_or(DEFAULT_LOG_LINES);
    let mut command = SystemdUserManager::new().journal_command(
        &unit_name(&instance.name),
        lines,
        arguments.follow,
    );
    let error = command.exec();
    eprintln!("ds: error: cannot run journalctl: {error}");
    Ok(exit_code::TOOL_FAILURE)
}
