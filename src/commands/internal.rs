//! `ds internal launch-app <instance>`: what the systemd unit of an app runs.
//! It reads the registry without registering anything, builds the environment
//! of the instance the way `ds up` does, and replaces itself with the `run`
//! key, so systemd supervises the app itself and not `ds`.

use std::path::Path;

use crate::app_unit::{belongs_to_unit, unit_name};
use crate::checkout::Checkout;
use crate::cli::args::InternalAction;
use crate::cli::exit_code;
use crate::commands::cleanup::run_cleanup;
use crate::commands::launch::exec_shell_script;
use crate::commands::machine::{Machine, load_instance_context};
use crate::commands::ui::serve::run_ui_serve;
use crate::error::ToolError;
use crate::ui_server::wrapper::run_ui_action;

const OWN_CGROUP_FILE: &str = "/proc/self/cgroup";
const NOT_IN_UNIT_MESSAGE: &str =
    "ds: error: this command is run by systemd for the app of an instance, not by hand";

/// Runs one internal action.
pub fn run_internal(action: &InternalAction) -> Result<u8, ToolError> {
    match action {
        InternalAction::LaunchApp { instance } => launch_app(instance),
        InternalAction::UiServe => run_ui_serve(),
        InternalAction::Cleanup => {
            run_cleanup()?;
            Ok(exit_code::SUCCESS)
        }
        InternalAction::UiAction {
            action,
            instance,
            digest,
        } => run_ui_action(action, instance, digest.as_deref()),
    }
}

fn launch_app(instance_name: &str) -> Result<u8, ToolError> {
    if !is_in_own_unit(instance_name) {
        eprintln!("{NOT_IN_UNIT_MESSAGE}");
        return Ok(exit_code::ERROR);
    }
    let machine = Machine::from_process()?;
    let registry = machine.store.read()?;
    let Some(instance) = registry
        .instances
        .iter()
        .find(|instance| instance.name == instance_name)
    else {
        eprintln!("ds: error: the instance {instance_name} is not registered any more");
        return Ok(exit_code::ERROR);
    };
    if !Path::new(&instance.path).is_dir() {
        eprintln!("ds: error: the folder of the instance {instance_name} is gone");
        return Ok(exit_code::ERROR);
    }
    let checkout = Checkout::locate(&instance.path)?;
    let context = load_instance_context(&checkout, instance)?;
    let Some(run) = context.config.run.as_deref() else {
        eprintln!("ds: error: the instance {instance_name} has no run key any more");
        return Ok(exit_code::ERROR);
    };
    Ok(exec_shell_script(run, &context.environment))
}

pub(super) fn is_in_own_unit(instance_name: &str) -> bool {
    std::fs::read_to_string(OWN_CGROUP_FILE)
        .is_ok_and(|text| belongs_to_unit(&text, &unit_name(instance_name)))
}
