//! Running one `ds` command for the server: its own working directory, no
//! input, a time limit, and the output kept.

use std::io;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::process::{CaptureFailure, capture_with_timeout};

const WORKING_DIRECTORY: &str = "/";

/// What a command printed and how it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    /// The exit code; `None` when a signal ended it.
    pub exit_code: Option<i32>,
    /// Everything on stdout.
    pub stdout: Vec<u8>,
    /// Everything on stderr.
    pub stderr: Vec<u8>,
}

/// Why a command gave no output.
#[derive(Debug)]
pub enum RunFailure {
    /// The program could not be started.
    Spawn(io::Error),
    /// It ran past the limit and was killed.
    TimedOut,
}

/// Runs `program` with `arguments` from `/`, stdin closed, killed after `timeout`.
pub fn run(
    program: &Path,
    arguments: &[String],
    timeout: Duration,
) -> Result<Finished, RunFailure> {
    let mut command = Command::new(program);
    command.args(arguments).current_dir(WORKING_DIRECTORY);
    match capture_with_timeout(command, timeout) {
        Ok(output) => Ok(Finished {
            exit_code: output.status.code(),
            stdout: output.stdout,
            stderr: output.stderr,
        }),
        Err(CaptureFailure::TimedOut) => Err(RunFailure::TimedOut),
        Err(CaptureFailure::Io(error)) => Err(RunFailure::Spawn(error)),
    }
}
