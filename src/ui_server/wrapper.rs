//! `ds internal ui-action`: what the transient scope of an action runs. It
//! runs the `ds` command of the action and writes what it did to files, so the
//! outcome survives the server that asked for it.

use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::action_files::{
    ResultFile, RunningFile, actions_directory, create_directory, remove_if_present, result_path,
    running_path, write_json,
};
use super::command::{RunFailure, run};
use super::routes::{ActionKind, is_valid_name};
use crate::cli::exit_code;
use crate::error::ToolError;
use crate::kept_worktrees::utc_timestamp;
use crate::paths::DevslotPaths;

/// The longest an action may run before its command is killed.
pub const ACTION_TIMEOUT: Duration = Duration::from_mins(10);

const OWN_PROGRAM: &str = "/proc/self/exe";
const MAX_STDOUT_BYTES: usize = 512 * 1024;
const MAX_STDERR_BYTES: usize = 64 * 1024;
const USAGE_MESSAGE: &str = "ds: error: this command is run by the web interface, not by hand";

/// Runs the action named by `label` on `instance`. Exits 0 once the result is
/// written, whatever the command did.
pub fn run_ui_action(label: &str, instance: &str, digest: Option<&str>) -> Result<u8, ToolError> {
    let Some(kind) = ActionKind::parse(label, digest).filter(|_| is_valid_name(instance)) else {
        eprintln!("{USAGE_MESSAGE}");
        return Ok(exit_code::USAGE);
    };
    let paths = DevslotPaths::from_process()?;
    let directory = actions_directory(paths.state_directory());
    match perform(
        Path::new(OWN_PROGRAM),
        &directory,
        instance,
        &kind,
        ACTION_TIMEOUT,
    ) {
        Ok(()) => Ok(exit_code::SUCCESS),
        Err(error) => {
            eprintln!("ds: error: cannot record the action: {error}");
            Ok(exit_code::TOOL_FAILURE)
        }
    }
}

/// Runs `kind` on `instance` with `program`, keeping the files of
/// `directory` up to date.
pub fn perform(
    program: &Path,
    directory: &Path,
    instance: &str,
    kind: &ActionKind,
    timeout: Duration,
) -> io::Result<()> {
    create_directory(directory)?;
    remove_if_present(&result_path(directory, instance));
    let running = running_path(directory, instance);
    write_json(
        &running,
        &RunningFile {
            action: kind.label().to_owned(),
            since: now(),
            pid: std::process::id(),
        },
    )?;
    let outcome = run(program, &kind.command(instance), timeout);
    let result = result_of(kind, outcome);
    let written = write_json(&result_path(directory, instance), &result);
    remove_if_present(&running);
    written
}

fn result_of(
    kind: &ActionKind,
    outcome: Result<super::command::Finished, RunFailure>,
) -> ResultFile {
    let (exit_code, stdout, stderr) = match outcome {
        Ok(finished) => (
            finished.exit_code,
            lossy_head(&finished.stdout, MAX_STDOUT_BYTES),
            lossy_tail(&finished.stderr, MAX_STDERR_BYTES),
        ),
        Err(RunFailure::TimedOut) => (
            None,
            String::new(),
            "the command ran too long and was stopped".to_owned(),
        ),
        Err(RunFailure::Spawn(error)) => (None, String::new(), format!("cannot run ds: {error}")),
    };
    ResultFile {
        action: kind.label().to_owned(),
        exit_code,
        finished_at: now(),
        stdout,
        stderr,
    }
}

fn now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    utc_timestamp(seconds)
}

fn lossy_head(bytes: &[u8], limit: usize) -> String {
    let kept = &bytes[..bytes.len().min(limit)];
    String::from_utf8_lossy(kept).into_owned()
}

fn lossy_tail(bytes: &[u8], limit: usize) -> String {
    let kept = &bytes[bytes.len().saturating_sub(limit)..];
    String::from_utf8_lossy(kept).into_owned()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use pretty_assertions::assert_eq;

    use super::super::action_files::{ResultFile, read_json};
    use super::*;
    use crate::cli::exit_code;

    fn fake_program(directory: &Path, script: &str) -> std::path::PathBuf {
        let path = directory.join("fake-ds");
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn should_record_the_exit_code_and_output_of_the_command_then_clear_the_running_file() {
        let scratch = tempfile::tempdir().unwrap();
        let program = fake_program(
            scratch.path(),
            "#!/bin/sh\necho \"args: $*\"\necho oops >&2\nexit 5\n",
        );
        let directory = scratch.path().join("actions");

        perform(
            &program,
            &directory,
            "app-1",
            &ActionKind::Start,
            Duration::from_secs(10),
        )
        .unwrap();

        let result: ResultFile = read_json(&result_path(&directory, "app-1")).unwrap();
        assert_eq!(result.exit_code, Some(5));
        assert_eq!(result.stdout, "args: up --instance=app-1\n");
        assert_eq!(result.stderr, "oops\n");
        assert_eq!(result.action, "start");
        assert!(!running_path(&directory, "app-1").exists());
    }

    #[test]
    fn should_leave_the_running_file_while_the_command_runs_and_drop_the_old_result() {
        let scratch = tempfile::tempdir().unwrap();
        let directory = scratch.path().join("actions");
        let seen = scratch.path().join("seen");
        let script = format!(
            "#!/bin/sh\nls {dir} > {seen}\nexit 0\n",
            dir = directory.display(),
            seen = seen.display()
        );
        let program = fake_program(scratch.path(), &script);
        std::fs::create_dir_all(&directory).unwrap();
        write_json(
            &result_path(&directory, "app-1"),
            &ResultFile {
                action: "stop".to_owned(),
                exit_code: Some(1),
                finished_at: String::new(),
                stdout: String::new(),
                stderr: String::new(),
            },
        )
        .unwrap();

        perform(
            &program,
            &directory,
            "app-1",
            &ActionKind::Restart,
            Duration::from_secs(10),
        )
        .unwrap();

        assert_eq!(
            std::fs::read_to_string(seen).unwrap(),
            "app-1.running.json\n"
        );
    }

    #[test]
    fn should_record_a_command_that_runs_too_long_as_killed() {
        let scratch = tempfile::tempdir().unwrap();
        let program = fake_program(scratch.path(), "#!/bin/sh\nsleep 30\n");
        let directory = scratch.path().join("actions");

        perform(
            &program,
            &directory,
            "app-1",
            &ActionKind::Stop,
            Duration::from_millis(300),
        )
        .unwrap();

        let result: ResultFile = read_json(&result_path(&directory, "app-1")).unwrap();
        assert_eq!(result.exit_code, None);
        assert!(result.stderr.contains("too long"));
    }

    #[test]
    fn should_record_a_program_that_cannot_start() {
        let scratch = tempfile::tempdir().unwrap();
        let directory = scratch.path().join("actions");

        perform(
            &scratch.path().join("missing"),
            &directory,
            "app-1",
            &ActionKind::Start,
            Duration::from_secs(5),
        )
        .unwrap();

        let result: ResultFile = read_json(&result_path(&directory, "app-1")).unwrap();
        assert_eq!(result.exit_code, None);
        assert!(result.stderr.starts_with("cannot run ds"));
    }

    #[test]
    fn should_refuse_a_label_or_name_the_table_does_not_allow() {
        assert_eq!(
            run_ui_action("rm", "app-1", None).unwrap(),
            exit_code::USAGE
        );
        assert_eq!(
            run_ui_action("start", "--force", None).unwrap(),
            exit_code::USAGE
        );
        assert_eq!(
            run_ui_action("remove", "app-1", Some("bad")).unwrap(),
            exit_code::USAGE
        );
    }
}
