//! `ds restart`: stop the app of this checkout's instance, then start it again
//! with the configuration of now, the way `ds up` starts it.

use crate::app_unit::{SystemdUserManager, UnitManager, unit_name};
use crate::cli::args::UpArguments;
use crate::cli::exit_code;
use crate::cli::style::ColorChoice;
use crate::commands::machine::{Machine, locate_checkout};
use crate::commands::up::run_up;
use crate::error::ToolError;
use crate::project_config::ProjectConfig;

const NO_RUN_KEY_MESSAGE: &str = "ds: error: this checkout has no run key: nothing to restart";
const NO_SERVICE_MANAGER_MESSAGE: &str =
    "ds: error: the systemd user manager cannot be reached from this process";

/// Stops the app, then runs `ds up`.
pub fn run_restart(color: ColorChoice) -> Result<u8, ToolError> {
    let checkout = locate_checkout()?;
    if ProjectConfig::load(&checkout.root)?.run.is_none() {
        eprintln!("{NO_RUN_KEY_MESSAGE}");
        return Ok(exit_code::ERROR);
    }
    let manager = SystemdUserManager::new();
    if !manager.is_reachable() {
        eprintln!("{NO_SERVICE_MANAGER_MESSAGE}");
        return Ok(exit_code::NO_SERVICE_MANAGER);
    }
    let machine = Machine::from_process()?;
    if let Some(instance) = machine.store.read()?.find(&checkout.root) {
        manager.stop(&unit_name(&instance.name))?;
    }
    run_up(
        color,
        &UpArguments {
            no_run: false,
            no_wait: false,
        },
    )
}
