//! `GET /api/instances/{name}/logs` and `/removal`: one `ds` command, run
//! and answered at once.

use super::command::{RunFailure, run};
use super::finished_reply::{Shape, finished_reply};
use super::output::tail;
use super::reply::{Envelope, Reply};
use super::routes::ReadKind;
use super::{READ_TIMEOUT, REMOVAL_PREVIEW_TIMEOUT, Shared};

/// The answer to a read of `instance`.
pub fn reply(shared: &Shared, kind: ReadKind, instance: &str) -> Reply {
    let Some(_permit) = shared.commands.try_acquire() else {
        return Reply::error(429, "busy");
    };
    let (shape, timeout) = match kind {
        ReadKind::Logs => (Shape::Lines, READ_TIMEOUT),
        ReadKind::Removal => (Shape::Json, REMOVAL_PREVIEW_TIMEOUT),
    };
    match run(&shared.settings.program, &kind.command(instance), timeout) {
        Ok(finished) => finished_reply(
            finished.exit_code,
            &finished.stdout,
            &finished.stderr,
            shape,
        ),
        Err(failure) => failure_reply(&failure),
    }
}

fn failure_reply(failure: &RunFailure) -> Reply {
    let message = match failure {
        RunFailure::TimedOut => "the command ran too long and was stopped".to_owned(),
        RunFailure::Spawn(error) => format!("cannot run ds: {error}"),
    };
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::REMOVAL_PREVIEW_TIMEOUT;

    const WORST_PREVIEW: Duration = Duration::from_secs(80);

    #[test]
    fn should_let_a_removal_preview_run_past_its_worst_case() {
        assert!(REMOVAL_PREVIEW_TIMEOUT > WORST_PREVIEW);
    }
}
