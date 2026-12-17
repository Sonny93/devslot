//! `ds ui status`: whether the server runs, where, and what its actions did.

use std::fmt::Write as _;

use crate::app_unit::{ActiveState, SystemdUserManager, UnitDetails, UnitManager};
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::error::ToolError;
use crate::kept_worktrees::utc_timestamp;
use crate::ui_server::action_files::{ActionStatus, actions_directory, summaries};
use crate::ui_unit;

use super::UiContext;

/// Prints the state of the server and of its actions.
pub fn run_ui_status(context: &UiContext) -> Result<u8, ToolError> {
    let manager = SystemdUserManager::new();
    let details = running_details(&manager, &context.unit);
    let mut text = match &details {
        Some(details) if is_running(details) => format!(
            "state: running\nsince: {}\n",
            details
                .since
                .map_or_else(|| "unknown".to_owned(), utc_timestamp)
        ),
        Some(_) => "state: stopped\n".to_owned(),
        None => "state: unknown (the systemd user manager did not answer)\n".to_owned(),
    };
    let _ = writeln!(text, "url: {}", ui_unit::url(context.port));
    text.push_str(&actions_text(context));
    write_stdout(&text)?;
    Ok(exit_code::SUCCESS)
}

/// The details of `unit`, `None` when systemd cannot be asked.
pub fn running_details(manager: &SystemdUserManager, unit: &str) -> Option<UnitDetails> {
    if !manager.is_reachable() {
        return None;
    }
    manager.details(&[unit.to_owned()]).ok()?.into_iter().next()
}

/// Whether `details` describe a server that runs.
pub fn is_running(details: &UnitDetails) -> bool {
    details.state.is_loaded
        && matches!(
            details.state.active,
            ActiveState::Active | ActiveState::Activating
        )
}

/// One line per action in progress or last finished, empty when none.
pub fn actions_text(context: &UiContext) -> String {
    let found = summaries(&actions_directory(&context.state_directory()));
    let mut text = String::new();
    for summary in found {
        let line = match summary.status {
            ActionStatus::Running { since } => format!(
                "action: {} {} running since {since}",
                summary.instance, summary.action
            ),
            ActionStatus::Finished {
                exit_code,
                finished_at,
            } => format!(
                "action: {} {} finished at {finished_at} with {}",
                summary.instance,
                summary.action,
                exit_code.map_or_else(|| "no exit code".to_owned(), |code| format!("exit {code}"))
            ),
        };
        let _ = writeln!(text, "{line}");
    }
    text
}
