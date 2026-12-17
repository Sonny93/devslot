//! The `stop` hook event: when a session is about to end its turn in a
//! registered checkout whose worktree has no description yet, blocks the stop
//! once and tells the agent to run `ds describe`. The hook calls no model and
//! reads no transcript: the agent writes the description itself. It never
//! fails the stop: whatever goes wrong (input, git, registry, state folder),
//! the session is let go, because a Stop hook that exits 2 would block it.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::input::read_input;
use crate::checkout::Checkout;
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::commands::machine::Machine;
use crate::describe_prompts::claim_first_ask;
use crate::registry::store::RegistryStore;

pub(super) const BLOCK_REASON: &str = "This worktree has no description yet. Run ds describe \"<one line, 200 characters at most: what this worktree is for>\" (add --ticket <the https link of the ticket> when the work has one), then carry on with your reply. Run it again whenever the subject of the work changes.";

#[derive(Debug, Deserialize)]
struct StopInput {
    cwd: PathBuf,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    stop_hook_active: bool,
}

/// Reads the hook input from stdin and prints the block decision when the
/// worktree needs a description. Always exits 0.
pub fn run_stop() -> u8 {
    let Ok(input) = read_input::<StopInput>(std::io::stdin()) else {
        return exit_code::SUCCESS;
    };
    let Ok(machine) = Machine::from_process() else {
        return exit_code::SUCCESS;
    };
    if should_block(&input, &machine.store, machine.paths.state_directory()) {
        let _ = write_stdout(&block_decision());
    }
    exit_code::SUCCESS
}

fn block_decision() -> String {
    format!(
        "{}\n",
        serde_json::json!({"decision": "block", "reason": BLOCK_REASON})
    )
}

fn should_block(input: &StopInput, store: &RegistryStore, state_directory: &Path) -> bool {
    if input.stop_hook_active {
        return false;
    }
    let Some(session_id) = input.session_id.as_deref() else {
        return false;
    };
    if !is_checkout_without_description(&input.cwd, store) {
        return false;
    }
    claim_first_ask(state_directory, session_id).unwrap_or(false)
}

fn is_checkout_without_description(directory: &Path, store: &RegistryStore) -> bool {
    let Ok(checkout) = Checkout::locate(directory) else {
        return false;
    };
    let Ok(registry) = store.read() else {
        return false;
    };
    registry
        .find(&checkout.root)
        .is_some_and(|instance| instance.note.description.is_none())
}
