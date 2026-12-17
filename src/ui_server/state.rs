//! `GET /api/state`: the listing of the machine, one `ds ls --json` run
//! shared by every request that arrives while it runs.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::action_files::{ActionStatus, actions_directory, running_summaries};
use super::command::{RunFailure, run};
use super::finished_reply::parse_object;
use super::output::tail;
use super::reply::{Envelope, Reply};
use super::routes::state_command;
use super::{READ_TIMEOUT, Shared};
use crate::kept_worktrees::utc_timestamp;

const UI_VERSION: u32 = 1;
const BUILD_COMMIT: &str = match option_env!("DEVSLOT_BUILD_COMMIT") {
    Some(commit) => commit,
    None => "",
};

/// What one `ds ls --json` run gave.
#[derive(Debug, Clone)]
pub enum Listing {
    /// Too many commands were already running.
    Busy,
    /// The command failed or printed nothing usable.
    Failed {
        /// The exit code, when it ended by itself.
        exit_code: Option<i32>,
        /// The tail of its stderr.
        output: String,
    },
    /// The parsed listing.
    Read(Value),
}

/// The answer to `GET /api/state`.
pub fn reply(shared: &Shared) -> Reply {
    match shared.listings.run(|| read_listing(shared)) {
        Listing::Busy => Reply::error(429, "busy"),
        Listing::Failed { exit_code, output } => Reply::api(
            503,
            &Envelope {
                ok: false,
                error: Some("listing_failed"),
                exit_code,
                output,
                result: None,
            },
        ),
        Listing::Read(listing) => Reply::api(
            200,
            &Envelope {
                ok: true,
                error: None,
                exit_code: Some(0),
                output: String::new(),
                result: Some(state_of(shared, &listing)),
            },
        ),
    }
}

fn read_listing(shared: &Shared) -> Listing {
    let Some(_permit) = shared.commands.try_acquire() else {
        return Listing::Busy;
    };
    match run(&shared.settings.program, &state_command(), READ_TIMEOUT) {
        Err(RunFailure::TimedOut) => failed(None, "ds ls --json ran too long and was stopped"),
        Err(RunFailure::Spawn(error)) => failed(None, &format!("cannot run ds: {error}")),
        Ok(finished) => match parse_object(&finished.stdout) {
            Some(listing) if finished.exit_code == Some(0) => Listing::Read(listing),
            _ => Listing::Failed {
                exit_code: finished.exit_code,
                output: tail(&finished.stderr),
            },
        },
    }
}

fn failed(exit_code: Option<i32>, message: &str) -> Listing {
    Listing::Failed {
        exit_code,
        output: message.to_owned(),
    }
}

fn state_of(shared: &Shared, listing: &Value) -> Value {
    json!({
        "ui_version": UI_VERSION,
        "machine": shared.settings.machine,
        "ds": { "version": env!("CARGO_PKG_VERSION"), "commit": BUILD_COMMIT },
        "read_at": now(),
        "actions": running_actions(shared),
        "listing": listing,
    })
}

fn running_actions(shared: &Shared) -> Vec<Value> {
    running_summaries(&actions_directory(&shared.settings.state_directory))
        .into_iter()
        .filter_map(|summary| match summary.status {
            ActionStatus::Running { since } => Some(json!({
                "instance": summary.instance,
                "action": summary.action,
                "since": since,
            })),
            ActionStatus::Finished { .. } => None,
        })
        .collect()
}

fn now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    utc_timestamp(seconds)
}
