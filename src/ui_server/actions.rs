//! `POST /api/instances/{name}/...`: one action at a time per instance. Each
//! action runs in its own transient scope, `devslot-ui-action-<instance>`: the
//! name of the scope is the lock, and the scope outlives the server.

use std::io;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::Shared;
use super::action_files::{
    ResultFile, actions_directory, create_directory, read_json, result_path,
};
use super::finished_reply::{Shape, finished_reply};
use super::output::tail;
use super::reply::{Envelope, Reply};
use super::routes::ActionRequest;
use super::wrapper::ACTION_TIMEOUT;
use crate::process::{CaptureFailure, capture_with_timeout};

const UNIT_PREFIX: &str = "devslot-ui-action-";
const WAIT_GRACE: Duration = Duration::from_secs(60);
const WORKING_DIRECTORY: &str = "/";
const OUTDATED_MESSAGE: &str =
    "this server runs a ds that was replaced: run ds ui stop && ds ui start";
const BUSY_WORDS: &str = "already";

/// The name of the scope that holds the action on `instance`.
pub fn unit_name(instance: &str) -> String {
    format!("{UNIT_PREFIX}{instance}")
}

/// Runs `request` and answers with what the action did.
pub fn reply(shared: &Shared, request: &ActionRequest) -> Reply {
    if (shared.settings.is_outdated)() {
        return Reply::api(503, &outdated());
    }
    let Some(_permit) = shared.actions.try_acquire() else {
        return Reply::error(429, "busy");
    };
    let directory = actions_directory(&shared.settings.state_directory);
    if let Err(error) = create_directory(&directory) {
        return failed(&format!("cannot prepare the state folder: {error}"));
    }
    match launch(shared, request) {
        Ok(()) => {
            shared.listings.forget_running();
            result_reply(&directory, request)
        }
        Err(Launch::Busy) => Reply::error(409, "instance_busy"),
        Err(Launch::NoSystemd) => Reply::error(503, "no_systemd"),
        Err(Launch::Failed(message)) => {
            shared.listings.forget_running();
            failed(&message)
        }
    }
}

enum Launch {
    Busy,
    NoSystemd,
    Failed(String),
}

fn launch(shared: &Shared, request: &ActionRequest) -> Result<(), Launch> {
    let output = capture_with_timeout(scope_command(shared, request), ACTION_TIMEOUT + WAIT_GRACE)
        .map_err(|failure| match failure {
            CaptureFailure::Io(error) if error.kind() == io::ErrorKind::NotFound => {
                Launch::NoSystemd
            }
            CaptureFailure::Io(error) => {
                Launch::Failed(format!("cannot start the action: {error}"))
            }
            CaptureFailure::TimedOut => {
                Launch::Failed("the action ran too long and was stopped".to_owned())
            }
        })?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains(BUSY_WORDS) {
        return Err(Launch::Busy);
    }
    Err(Launch::Failed(tail(stderr.as_bytes())))
}

fn scope_command(shared: &Shared, request: &ActionRequest) -> Command {
    let mut command = Command::new(&shared.settings.systemd_run);
    command
        .args(["--user", "--scope", "--quiet", "--collect"])
        .arg(format!("--unit={}", unit_name(&request.instance)))
        .arg("--description=devslot web interface action")
        .arg("--")
        .arg(&shared.settings.action_program)
        .args([
            "internal",
            "ui-action",
            request.kind.label(),
            &request.instance,
        ])
        .current_dir(WORKING_DIRECTORY);
    if let super::routes::ActionKind::Remove { digest } = &request.kind {
        command.arg(digest);
    }
    command
}

fn result_reply(directory: &Path, request: &ActionRequest) -> Reply {
    let label = request.kind.label();
    let file: Option<ResultFile> = read_json(&result_path(directory, &request.instance));
    let Some(file) = file.filter(|file| file.action == label) else {
        return failed("the action left no result");
    };
    let shape = if request.kind.prints_json() {
        Shape::Json
    } else {
        Shape::Text
    };
    finished_reply(
        file.exit_code,
        file.stdout.as_bytes(),
        file.stderr.as_bytes(),
        shape,
    )
}

fn outdated() -> Envelope {
    Envelope {
        ok: false,
        error: Some("outdated"),
        exit_code: None,
        output: OUTDATED_MESSAGE.to_owned(),
        result: None,
    }
}

fn failed(message: &str) -> Reply {
    Reply::api(
        500,
        &Envelope {
            ok: false,
            error: Some("failed"),
            exit_code: None,
            output: tail(message.as_bytes()),
            result: None,
        },
    )
}
