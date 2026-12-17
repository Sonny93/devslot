//! `ds ui stop`: stop the server. The actions it started keep running.

use crate::app_unit::{SystemdUserManager, UnitManager};
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::error::ToolError;

use super::UiContext;

const STOPPED_MESSAGE: &str =
    "the web interface server is stopped; the actions it started keep running\n";
const NOT_RUNNING_MESSAGE: &str = "the web interface server was not running\n";

/// Stops the unit of the server; exits 0 when there was nothing to stop.
pub fn run_ui_stop(context: &UiContext) -> Result<u8, ToolError> {
    let manager = SystemdUserManager::new();
    if !manager.is_reachable() {
        write_stdout(NOT_RUNNING_MESSAGE)?;
        return Ok(exit_code::SUCCESS);
    }
    let was_loaded = manager
        .state(&context.unit)
        .is_ok_and(|state| state.is_loaded);
    if let Err(error) = manager.stop(&context.unit) {
        eprintln!("ds: error: cannot stop the web interface server: {error}");
        return Ok(exit_code::TOOL_FAILURE);
    }
    write_stdout(if was_loaded {
        STOPPED_MESSAGE
    } else {
        NOT_RUNNING_MESSAGE
    })?;
    Ok(exit_code::SUCCESS)
}
