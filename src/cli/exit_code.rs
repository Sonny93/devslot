//! The exit codes of the `ds` command, as documented in `--help`.

/// Everything went well.
pub const SUCCESS: u8 = 0;
/// `doctor`: at least one error was found in the project.
pub const ERROR: u8 = 1;
/// The command line is invalid. Returned by the argument parser itself.
pub const USAGE: u8 = 2;
/// The tool itself failed: Docker or git unavailable, unreadable file, timeout.
pub const TOOL_FAILURE: u8 = 2;
/// `worktree land`: the base was fast-forwarded locally but not pushed.
pub const BASE_NOT_PUSHED: u8 = 3;
/// `up`, `down`, `restart`, `logs` with `--instance`: no registered instance has that name.
pub const UNKNOWN_INSTANCE: u8 = 4;
/// `up`, `restart`: a port of the instance is used by another program.
pub const PORT_BUSY: u8 = 5;
/// `up`, `restart`: the app stopped right after it started; `reset`: the data is
/// reset but the app was not started again.
pub const APP_FAILED: u8 = 6;
/// `up`, `restart`: the systemd user manager cannot be reached from this process.
pub const NO_SERVICE_MANAGER: u8 = 7;
/// `run`: the command was found but could not be executed.
pub const COMMAND_NOT_EXECUTABLE: u8 = 126;
/// `run`: the command was not found.
pub const COMMAND_NOT_FOUND: u8 = 127;

fn format_codes(codes: &[(u8, &str)]) -> String {
    codes
        .iter()
        .map(|(code, meaning)| format!("  {code:<3}  {meaning}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The exit codes in the form the top-level `--help` shows them.
pub fn describe_exit_codes() -> String {
    [
        (SUCCESS, "success"),
        (
            ERROR,
            "error (doctor: at least one error was found; env, down, reset: checkout not registered; run, up, ensure: refused to register or start; init: refused; down, reset, rm, prune, worktree rm: refused, Compose failed or git refused)",
        ),
        (USAGE, "invalid usage, or the tool itself failed"),
    ]
    .map(|(code, meaning)| format!("  {code}  {meaning}"))
    .join("\n")
}

/// The exit codes in the form `ds env --help` shows them.
pub fn describe_env_exit_codes() -> String {
    format_codes(&[
        (SUCCESS, "the environment was printed"),
        (ERROR, "this checkout is not registered"),
        (
            TOOL_FAILURE,
            "the tool itself failed (unreadable config or registry, invalid [env]), or invalid usage",
        ),
    ])
}

/// The exit codes in the form `ds describe --help` shows them.
pub fn describe_describe_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "the description and the ticket of this checkout were printed (after being written when given)",
        ),
        (
            ERROR,
            "this checkout is not registered, or the description or the ticket link is refused (nothing is written)",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed (unreadable or locked registry), or invalid usage",
        ),
    ])
}

/// The exit codes in the form `ds init --help` shows them.
pub fn describe_init_exit_codes() -> String {
    format_codes(&[
        (SUCCESS, "devslot.toml was created"),
        (
            ERROR,
            "refused: devslot.toml exists, --run is missing, or the content is not valid (nothing is written)",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed (git unavailable), or invalid usage",
        ),
    ])
}

/// The exit codes in the form `ds info --help` shows them.
pub fn describe_info_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "the information was printed (also for an unregistered checkout)",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed (unreadable config or registry), or invalid usage",
        ),
    ])
}

/// The exit codes in the form `ds run --help` shows them.
pub fn describe_run_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "the command's own exit code, whatever it is (1 can also mean ds refused to start it)",
        ),
        (
            ERROR,
            "ds refused to start the command: the checks found an error, or no slot or port is free",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed (Docker or git unavailable, registry locked, unreadable file), or invalid usage",
        ),
        (
            COMMAND_NOT_EXECUTABLE,
            "the command was found but cannot be executed (permission denied, no interpreter)",
        ),
        (COMMAND_NOT_FOUND, "the command was not found"),
    ])
}

/// The exit codes in the form `ds up --help` shows them.
pub fn describe_up_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "the services are up and the app runs in the background (or already ran, or there is no run key, or --no-run)",
        ),
        (
            ERROR,
            "ds refused to start: the checks found an error, no slot is free, the services did not start, or the folder of the --instance is gone",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed (Docker or git unavailable, registry locked, unreadable file), or invalid usage",
        ),
        (
            UNKNOWN_INSTANCE,
            "no instance has the name given to --instance",
        ),
        (
            PORT_BUSY,
            "a port of the instance is used by another program",
        ),
        (
            APP_FAILED,
            "the app stopped right after it started: its last log lines are printed",
        ),
        (
            NO_SERVICE_MANAGER,
            "no systemd user manager is reachable from this process: nothing was started; ds up --no-run starts the services only",
        ),
    ])
}

/// The exit codes in the form `ds restart --help` shows them.
pub fn describe_restart_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "the app was stopped and started again in the background",
        ),
        (
            ERROR,
            "nothing to restart (no run key), the folder of the --instance is gone, or ds refused to start",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed (Docker, git or systemd unavailable, registry locked, unreadable file), or invalid usage",
        ),
        (
            UNKNOWN_INSTANCE,
            "no instance has the name given to --instance",
        ),
        (
            PORT_BUSY,
            "a port of the instance is used by another program",
        ),
        (
            APP_FAILED,
            "the app stopped right after it started: its last log lines are printed",
        ),
        (
            NO_SERVICE_MANAGER,
            "no systemd user manager is reachable from this process",
        ),
    ])
}

/// The exit codes in the form `ds logs --help` shows them.
pub fn describe_logs_exit_codes() -> String {
    format_codes(&[
        (SUCCESS, "the log was printed"),
        (ERROR, "this checkout is not registered"),
        (
            TOOL_FAILURE,
            "the tool itself failed, or invalid usage (also a --instance name with characters outside a-z, 0-9, _ and -); once journalctl runs, its own exit code is passed through",
        ),
        (
            UNKNOWN_INSTANCE,
            "no instance has the name given to --instance",
        ),
    ])
}

/// The exit codes in the form `ds ensure --help` shows them.
pub fn describe_ensure_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "the checkout is registered and its .env is current, or there was nothing to do (outside git, outside [auto], opted out, no dev compose)",
        ),
        (
            ERROR,
            "ds refused: the checks found an error, or no slot is free",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed (Docker or git unavailable, registry locked, unreadable file), or invalid usage",
        ),
    ])
}

/// The exit codes in the form `ds ls --help` shows them.
pub fn describe_ls_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "the instances were listed (also when none is registered, or when Docker could not tell which ones run)",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed (unreadable registry), or invalid usage",
        ),
    ])
}

/// The exit codes in the form `ds ui --help` shows them.
pub fn describe_ui_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "the server was started, was already running, or was stopped (also when it was not running); status printed",
        ),
        (USAGE, "invalid usage"),
        (
            PORT_BUSY,
            "start: another program listens on the port of the interface",
        ),
        (
            NO_SERVICE_MANAGER,
            "start: the systemd user manager cannot be reached from this process",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed (unreadable configuration or state folder)",
        ),
    ])
}

/// The exit codes in the form `ds hook --help` shows them.
pub fn describe_hook_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "the hook did its job or had nothing to do; pre-tool-use always exits 0",
        ),
        (
            ERROR,
            "worktree-create: git refused to create the worktree; worktree-remove: git refused to remove it, the path is not the root of a linked worktree, or another session or program still runs in it",
        ),
        (
            TOOL_FAILURE,
            "the input on stdin is invalid, or the tool itself failed (git or a devslot file)",
        ),
    ])
}

/// The exit codes in the form `ds down --help` shows them.
pub fn describe_down_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "the app, its processes and the services are stopped (with --app-only: the app is stopped, or there is none)",
        ),
        (
            ERROR,
            "this checkout is not registered, the folder of the --instance is gone, the app or a process is still running, Compose failed, or --app-only could not reach the systemd user manager",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed (Docker unavailable, unreadable config or registry), or invalid usage",
        ),
        (
            UNKNOWN_INSTANCE,
            "no instance has the name given to --instance",
        ),
    ])
}

/// The exit codes in the form `ds reset --help` shows them.
pub fn describe_reset_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "the data is deleted, the services are started again, and so is the app when it was running (never with a service)",
        ),
        (
            ERROR,
            "this checkout is not registered, the service is unknown or shares a volume with another service, the app could not be stopped (nothing is deleted), or Compose failed (a stopped app stays stopped)",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed (Docker or systemd unavailable, unreadable config or registry), or invalid usage",
        ),
        (
            APP_FAILED,
            "the data is reset but the app was not started again: it failed to start, or devslot.toml has no run key any more",
        ),
    ])
}

/// The exit codes in the form `ds rm --help` shows them.
pub fn describe_rm_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "the checkout is back to its default configuration and opted out",
        ),
        (
            ERROR,
            "nothing was changed: no terminal to ask in and no --yes, the answer was no, .env cannot be rewritten, or Compose failed",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed; when the data is already deleted the message says so, and running ds rm again finishes the job",
        ),
    ])
}

/// The exit codes in the form `ds worktree add --help` shows them.
pub fn describe_worktree_add_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "the worktree is there, its path is the only line on stdout",
        ),
        (
            ERROR,
            "refused: not a git repository, the start or the base is not a branch ds accepts, a worktree or branch of that name has another base or branch, it is locked or being created, or git refused",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed (git unavailable or timed out, the base could not be recorded), or invalid usage or name",
        ),
    ])
}

/// The exit codes in the form `ds worktree land --help` shows them.
pub fn describe_worktree_land_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "the base was fast-forwarded and pushed, or pushing is disabled ([land] push = false), or there is no remote, or there was nothing to land",
        ),
        (
            ERROR,
            "nothing was landed: not a linked worktree, detached HEAD, no base known and no --onto, the target is not a local branch, uncommitted changes, the checkout of the target is missing, modified (another worktree) or in the middle of an operation, the base moved, another land onto it is running, or git refused",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed before the fast-forward (git unavailable or timed out, unreadable devslot.toml), or invalid usage",
        ),
        (
            BASE_NOT_PUSHED,
            "the base was fast-forwarded locally but not pushed (refused, unreachable, several remotes and none chosen); the branch is pushed instead when possible, nothing is deleted",
        ),
    ])
}

/// The exit codes in the form `ds worktree rm --help` shows them.
pub fn describe_worktree_rm_exit_codes() -> String {
    format_codes(&[
        (SUCCESS, "the worktree is removed"),
        (
            ERROR,
            "nothing was removed: not a linked worktree, locked, uncommitted changes, unpushed commits or processes in use by another session or program without --force, no terminal to ask in and no --yes, the answer was no, or git refused",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed (git unavailable, unreadable registry), or invalid usage or name",
        ),
        (
            UNKNOWN_INSTANCE,
            "no registered instance has the name given to --instance",
        ),
    ])
}

/// The exit codes in the form `ds prune --help` shows them.
pub fn describe_prune_exit_codes() -> String {
    format_codes(&[
        (
            SUCCESS,
            "nothing to prune, or every gone instance was cleaned and forgotten",
        ),
        (
            ERROR,
            "no terminal to ask in and no --yes, the answer was no, or at least one cleanup failed (that instance stays in the registry)",
        ),
        (
            TOOL_FAILURE,
            "the tool itself failed (unreadable config or registry, registry locked), or invalid usage",
        ),
    ])
}

/// The exit codes in the form `ds doctor --help` shows them.
pub fn describe_doctor_exit_codes() -> String {
    [
        (SUCCESS, "no error found (warnings are allowed)"),
        (ERROR, "at least one error was found"),
        (
            TOOL_FAILURE,
            "the tool itself failed (Docker or git unavailable, unreadable file, timeout), or invalid usage",
        ),
    ]
    .map(|(code, meaning)| format!("  {code}  {meaning}"))
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_list_every_code_with_its_meaning_when_describing_exit_codes() {
        let description = describe_exit_codes();

        assert!(
            [SUCCESS, ERROR, USAGE]
                .iter()
                .all(|code| description.contains(&format!("  {code}  ")))
        );
    }

    #[test]
    fn should_list_the_shell_codes_when_describing_run_exit_codes() {
        let description = describe_run_exit_codes();

        assert!(
            [
                SUCCESS,
                ERROR,
                TOOL_FAILURE,
                COMMAND_NOT_EXECUTABLE,
                COMMAND_NOT_FOUND
            ]
            .iter()
            .all(|code| description.contains(&format!("  {code}  ")))
        );
    }

    #[test]
    fn should_list_the_unregistered_code_when_describing_env_exit_codes() {
        assert!(describe_env_exit_codes().contains("  1    this checkout is not registered"));
    }

    #[test]
    fn should_list_success_for_an_unregistered_checkout_when_describing_info_exit_codes() {
        assert!(describe_info_exit_codes().contains("unregistered"));
    }

    #[test]
    fn should_list_the_app_codes_and_no_shell_code_when_describing_up_exit_codes() {
        let description = describe_up_exit_codes();

        assert!(
            [
                SUCCESS,
                ERROR,
                TOOL_FAILURE,
                UNKNOWN_INSTANCE,
                PORT_BUSY,
                APP_FAILED,
                NO_SERVICE_MANAGER
            ]
            .iter()
            .all(|code| description.contains(&format!("  {code}  ")))
        );
        assert!(!description.contains("  126  "));
        assert!(!description.contains("  127  "));
    }

    #[test]
    fn should_list_the_three_codes_when_describing_the_other_new_commands() {
        let descriptions = [
            describe_ensure_exit_codes(),
            describe_down_exit_codes(),
            describe_reset_exit_codes(),
            describe_rm_exit_codes(),
            describe_prune_exit_codes(),
            describe_worktree_rm_exit_codes(),
            describe_worktree_land_exit_codes(),
            describe_worktree_add_exit_codes(),
        ];

        assert!(descriptions.iter().all(|description| {
            [SUCCESS, ERROR, TOOL_FAILURE]
                .iter()
                .all(|code| description.contains(&format!("  {code}  ")))
        }));
    }

    #[test]
    fn should_list_every_code_with_its_meaning_when_describing_doctor_exit_codes() {
        let description = describe_doctor_exit_codes();

        assert!(
            [SUCCESS, ERROR, TOOL_FAILURE]
                .iter()
                .all(|code| description.contains(&format!("  {code}  ")))
        );
    }
}
