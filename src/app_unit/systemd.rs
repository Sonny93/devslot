//! The systemd user manager, reached through `systemctl --user` and
//! `systemd-run --user`.

use std::cell::OnceCell;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use super::{
    ActiveState, SLICE, ServiceSpec, StartOutcome, UnitDetails, UnitError, UnitManager, UnitSpec,
    UnitState, is_app_unit,
};
use crate::process::{CaptureFailure, CapturedOutput, capture_with_timeout};

/// The variable that replaces the `systemctl` program.
pub const SYSTEMCTL_VARIABLE: &str = "DEVSLOT_SYSTEMCTL";
/// The variable that replaces the `systemd-run` program.
pub const SYSTEMD_RUN_VARIABLE: &str = "DEVSLOT_SYSTEMD_RUN";
/// The variable that replaces the `journalctl` program.
pub const JOURNALCTL_VARIABLE: &str = "DEVSLOT_JOURNALCTL";

const SYSTEMCTL: &str = "systemctl";
const SYSTEMD_RUN: &str = "systemd-run";
const JOURNALCTL: &str = "journalctl";
const USER_FLAG: &str = "--user";
const RUNTIME_DIRECTORY_VARIABLE: &str = "XDG_RUNTIME_DIR";
const BUS_ADDRESS_VARIABLE: &str = "DBUS_SESSION_BUS_ADDRESS";
const FALLBACK_RUNTIME_PARENT: &str = "/run/user";
const QUERY_TIMEOUT: Duration = Duration::from_secs(5);
const START_TIMEOUT: Duration = Duration::from_secs(30);
const LISTING_TIMEOUT: Duration = Duration::from_secs(2);
const STOP_TIMEOUT: Duration = Duration::from_secs(20);
const STOP_TIMEOUT_SECONDS: &str = "10";
const ALREADY_LOADED_MESSAGE: &str = "already loaded";
const NOT_LOADED_MESSAGE: &str = "not loaded";
const STATE_PROPERTIES: [&str; 4] = ["LoadState", "ActiveState", "SubState", "Result"];
const DETAIL_PROPERTIES: [&str; 8] = [
    "Id",
    "LoadState",
    "ActiveState",
    "SubState",
    "Result",
    "StateChangeTimestamp",
    "MemoryCurrent",
    "ExecMainStatus",
];
const UNSET_MEMORY: u64 = u64::MAX;

/// `$VARIABLE` when set and not empty, else `default`.
pub fn program_from(variable: &str, default: &str) -> OsString {
    std::env::var_os(variable)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| OsString::from(default))
}

/// The systemd user manager of the current user.
#[derive(Debug, Default)]
pub struct SystemdUserManager {
    is_reachable: OnceCell<bool>,
}

impl SystemdUserManager {
    /// A manager that asks systemd the first time it is needed.
    pub fn new() -> Self {
        Self::default()
    }

    /// The `journalctl` command that prints the last `lines` lines of `unit`,
    /// and keeps printing when `is_following`.
    pub fn journal_command(&self, unit: &str, lines: u32, is_following: bool) -> Command {
        let mut command = Self::command(program_from(JOURNALCTL_VARIABLE, JOURNALCTL));
        command
            .arg(USER_FLAG)
            .args(["-u", unit, "-o", "cat", "--no-pager", "-n"])
            .arg(lines.to_string());
        if is_following {
            command.arg("-f");
        }
        command
    }

    fn command(program: OsString) -> Command {
        let mut command = Command::new(program);
        if let Some(directory) = fallback_runtime_directory() {
            command.env(RUNTIME_DIRECTORY_VARIABLE, directory);
        }
        command
    }

    /// Starts `spec` as a transient service outside the app slice, with no
    /// restart and no start at boot.
    pub fn start_service(&self, spec: &ServiceSpec) -> Result<StartOutcome, UnitError> {
        let mut command = Self::command(program_from(SYSTEMD_RUN_VARIABLE, SYSTEMD_RUN));
        command
            .arg(USER_FLAG)
            .args(["--quiet", "--collect"])
            .arg(format!("--unit={}", spec.unit))
            .arg(format!("--description={}", spec.description))
            .arg("--property=Type=exec")
            .arg("--property=Restart=no")
            .arg("--property=KillMode=control-group")
            .arg(format!("--property=TimeoutStopSec={STOP_TIMEOUT_SECONDS}"))
            .arg("--property=WorkingDirectory=/");
        for (name, value) in &spec.environment {
            command.arg(format!("--setenv={name}={value}"));
        }
        command.arg("--").args(&spec.command);
        let output = Self::run_within(SYSTEMD_RUN, command, START_TIMEOUT)?;
        if output.status.success() {
            return Ok(StartOutcome::Started);
        }
        let message = first_line_of(&output.stderr);
        if message.contains(ALREADY_LOADED_MESSAGE) {
            return Ok(StartOutcome::AlreadyLoaded);
        }
        Err(UnitError::Command {
            program: SYSTEMD_RUN,
            message,
        })
    }

    fn systemctl(arguments: &[&str]) -> Command {
        let mut command = Self::command(program_from(SYSTEMCTL_VARIABLE, SYSTEMCTL));
        command.arg(USER_FLAG).args(arguments);
        command
    }

    fn run(program: &'static str, command: Command) -> Result<CapturedOutput, UnitError> {
        Self::run_within(program, command, QUERY_TIMEOUT)
    }

    fn run_within(
        program: &'static str,
        command: Command,
        timeout: Duration,
    ) -> Result<CapturedOutput, UnitError> {
        capture_with_timeout(command, timeout).map_err(|failure| UnitError::Command {
            program,
            message: match failure {
                CaptureFailure::Io(error) => error.to_string(),
                CaptureFailure::TimedOut => "did not answer in time".to_owned(),
            },
        })
    }

    fn run_checked(program: &'static str, command: Command) -> Result<CapturedOutput, UnitError> {
        let output = Self::run(program, command)?;
        if output.status.success() {
            return Ok(output);
        }
        Err(UnitError::Command {
            program,
            message: first_line_of(&output.stderr),
        })
    }
}

/// `XDG_RUNTIME_DIR=/run/user/<uid>` when neither it nor a bus address is set
/// (a process started outside a login session) and that folder exists.
fn fallback_runtime_directory() -> Option<PathBuf> {
    if std::env::var_os(RUNTIME_DIRECTORY_VARIABLE).is_some()
        || std::env::var_os(BUS_ADDRESS_VARIABLE).is_some()
    {
        return None;
    }
    let directory =
        PathBuf::from(FALLBACK_RUNTIME_PARENT).join(rustix::process::getuid().as_raw().to_string());
    directory.is_dir().then_some(directory)
}

fn first_line_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

impl UnitManager for SystemdUserManager {
    fn is_reachable(&self) -> bool {
        *self.is_reachable.get_or_init(|| {
            let command = Self::systemctl(&["show", "--property=Version"]);
            Self::run(SYSTEMCTL, command).is_ok_and(|output| output.status.success())
        })
    }

    fn start(&self, spec: &UnitSpec) -> Result<StartOutcome, UnitError> {
        let mut command = Self::command(program_from(SYSTEMD_RUN_VARIABLE, SYSTEMD_RUN));
        command
            .arg(USER_FLAG)
            .arg("--quiet")
            .arg(format!("--unit={}", spec.unit))
            .arg(format!("--slice={SLICE}"))
            .arg("--property=Type=exec")
            .arg("--property=Restart=no")
            .arg("--property=KillMode=control-group")
            .arg(format!("--property=TimeoutStopSec={STOP_TIMEOUT_SECONDS}"))
            .arg(format!(
                "--property=WorkingDirectory={}",
                spec.working_directory.display()
            ))
            .arg(format!("--property=MemoryMax={}", spec.memory_max))
            .arg("--property=MemorySwapMax=0")
            .arg("--property=LogRateLimitIntervalSec=0")
            .arg(format!("--setenv=PATH={}", spec.path));
        for (name, value) in &spec.registry_locations {
            command.arg(format!("--setenv={name}={value}"));
        }
        command
            .arg("--")
            .arg(&spec.executable)
            .arg("internal")
            .arg("launch-app")
            .arg(&spec.instance);
        let output = Self::run_within(SYSTEMD_RUN, command, START_TIMEOUT)?;
        if output.status.success() {
            return Ok(StartOutcome::Started);
        }
        let message = first_line_of(&output.stderr);
        if message.contains(ALREADY_LOADED_MESSAGE) {
            return Ok(StartOutcome::AlreadyLoaded);
        }
        Err(UnitError::Command {
            program: SYSTEMD_RUN,
            message,
        })
    }

    fn state(&self, unit: &str) -> Result<UnitState, UnitError> {
        let mut arguments = vec!["show", unit];
        let properties: Vec<String> = STATE_PROPERTIES
            .iter()
            .map(|property| format!("--property={property}"))
            .collect();
        arguments.extend(properties.iter().map(String::as_str));
        let output = Self::run_checked(SYSTEMCTL, Self::systemctl(&arguments))?;
        Ok(parse_state(&String::from_utf8_lossy(&output.stdout)))
    }

    fn details(&self, units: &[String]) -> Result<Vec<UnitDetails>, UnitError> {
        if units.is_empty() {
            return Ok(Vec::new());
        }
        let mut arguments = vec!["show", "--timestamp=unix"];
        let properties: Vec<String> = DETAIL_PROPERTIES
            .iter()
            .map(|property| format!("--property={property}"))
            .collect();
        arguments.extend(properties.iter().map(String::as_str));
        arguments.extend(units.iter().map(String::as_str));
        let command = Self::systemctl(&arguments);
        let output = Self::run_within(SYSTEMCTL, command, LISTING_TIMEOUT)?;
        if !output.status.success() {
            return Err(UnitError::Command {
                program: SYSTEMCTL,
                message: first_line_of(&output.stderr),
            });
        }
        Ok(parse_details(
            &String::from_utf8_lossy(&output.stdout),
            units,
        ))
    }

    fn stop(&self, unit: &str) -> Result<(), UnitError> {
        if !self.state(unit)?.is_loaded {
            return Ok(());
        }
        let output = Self::run_within(SYSTEMCTL, Self::systemctl(&["stop", unit]), STOP_TIMEOUT)?;
        if !output.status.success() {
            return Err(UnitError::Command {
                program: SYSTEMCTL,
                message: first_line_of(&output.stderr),
            });
        }
        self.reset_failed(unit)
    }

    fn reset_failed(&self, unit: &str) -> Result<(), UnitError> {
        let output = Self::run(SYSTEMCTL, Self::systemctl(&["reset-failed", unit]))?;
        let message = first_line_of(&output.stderr);
        if output.status.success() || message.contains(NOT_LOADED_MESSAGE) {
            return Ok(());
        }
        Err(UnitError::Command {
            program: SYSTEMCTL,
            message,
        })
    }

    fn limit_total_memory(&self, value: &str) -> Result<(), UnitError> {
        let setting = format!("MemoryMax={value}");
        let command = Self::systemctl(&["set-property", "--runtime", SLICE, &setting]);
        Self::run_checked(SYSTEMCTL, command).map(|_| ())
    }

    fn app_units(&self) -> Result<Vec<String>, UnitError> {
        let command = Self::systemctl(&[
            "list-units",
            "--all",
            "--plain",
            "--no-legend",
            "--no-pager",
            "devslot-app-*.service",
        ]);
        let output = Self::run_checked(SYSTEMCTL, command)?;
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .filter(|unit| is_app_unit(unit))
            .map(str::to_owned)
            .collect())
    }

    fn manager_path(&self) -> Option<String> {
        let output = Self::run_checked(SYSTEMCTL, Self::systemctl(&["show-environment"])).ok()?;
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .find_map(|line| line.strip_prefix("PATH="))
            .map(str::to_owned)
    }

    fn recent_logs(&self, unit: &str, lines: u32) -> String {
        let command = self.journal_command(unit, lines, false);
        Self::run(JOURNALCTL, command)
            .map_or_default(|output| String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

fn value_of<'a>(text: &'a str, name: &str) -> &'a str {
    text.lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
        .unwrap_or_default()
}

/// The details of `units` from the output of `systemctl show` with several
/// units: one block per unit, found by its `Id`. A unit without a block is absent.
fn parse_details(text: &str, units: &[String]) -> Vec<UnitDetails> {
    let blocks: Vec<&str> = text.split("\n\n").collect();
    units
        .iter()
        .map(|unit| {
            blocks
                .iter()
                .find(|block| value_of(block, "Id") == unit)
                .map_or_else(UnitDetails::absent, |block| parse_block(block))
        })
        .collect()
}

fn parse_block(block: &str) -> UnitDetails {
    let state = parse_state(block);
    let is_loaded = state.is_loaded;
    UnitDetails {
        state,
        since: is_loaded
            .then(|| parse_unix_timestamp(value_of(block, "StateChangeTimestamp")))
            .flatten(),
        memory_bytes: value_of(block, "MemoryCurrent")
            .parse()
            .ok()
            .filter(|bytes| *bytes != UNSET_MEMORY),
        exit_status: value_of(block, "ExecMainStatus").parse().ok(),
    }
}

/// `@1765856000` (`--timestamp=unix`) as seconds; anything else is `None`.
fn parse_unix_timestamp(text: &str) -> Option<u64> {
    let seconds = text.strip_prefix('@')?;
    seconds
        .split('.')
        .next()?
        .parse()
        .ok()
        .filter(|seconds| *seconds > 0)
}

fn parse_state(text: &str) -> UnitState {
    let value_of = |name: &str| value_of(text, name);
    UnitState {
        is_loaded: value_of("LoadState") == "loaded",
        active: match value_of("ActiveState") {
            "active" => ActiveState::Active,
            "activating" => ActiveState::Activating,
            "deactivating" => ActiveState::Deactivating,
            "failed" => ActiveState::Failed,
            _ => ActiveState::Inactive,
        },
        result: value_of("Result").to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(unit: &str, active: &str, result: &str, extra: &str) -> String {
        format!(
            "Id={unit}\nLoadState=loaded\nActiveState={active}\nSubState=x\nResult={result}\n{extra}"
        )
    }

    #[test]
    fn should_read_the_details_of_each_unit_by_its_id() {
        let text = format!(
            "{}\n\n{}\n",
            block(
                "devslot-app-a.service",
                "active",
                "success",
                "StateChangeTimestamp=@1765856000\nMemoryCurrent=38797312\nExecMainStatus=0\n"
            ),
            block(
                "devslot-app-b.service",
                "failed",
                "exit-code",
                "StateChangeTimestamp=@1765856100\nMemoryCurrent=[not set]\nExecMainStatus=3\n"
            ),
        );
        let units = [
            "devslot-app-b.service".to_owned(),
            "devslot-app-a.service".to_owned(),
        ];

        let details = parse_details(&text, &units);

        assert_eq!(details[0].exit_status, Some(3));
        assert_eq!(details[0].memory_bytes, None);
        assert!(details[0].state.is_failed());
        assert_eq!(details[1].since, Some(1_765_856_000));
        assert_eq!(details[1].memory_bytes, Some(38_797_312));
    }

    #[test]
    fn should_read_a_unit_without_a_block_or_not_loaded_as_absent() {
        let text = "Id=devslot-app-a.service\nLoadState=not-found\nActiveState=inactive\nSubState=dead\nResult=success\nStateChangeTimestamp=\nMemoryCurrent=[not set]\nExecMainStatus=0\n";
        let units = [
            "devslot-app-a.service".to_owned(),
            "devslot-app-z.service".to_owned(),
        ];

        let details = parse_details(text, &units);

        assert_eq!(details[0].since, None);
        assert_eq!(details[1], UnitDetails::absent());
    }

    #[test]
    fn should_read_a_memory_that_systemd_reports_as_unset_as_unknown() {
        let text = block(
            "u.service",
            "active",
            "success",
            "MemoryCurrent=18446744073709551615\n",
        );

        assert_eq!(
            parse_details(&text, &["u.service".to_owned()])[0].memory_bytes,
            None
        );
    }

    #[test]
    fn should_read_a_running_unit() {
        let state =
            parse_state("LoadState=loaded\nActiveState=active\nSubState=running\nResult=success\n");

        assert!(state.is_loaded);
        assert_eq!(state.active, ActiveState::Active);
        assert!(state.is_running());
    }

    #[test]
    fn should_read_a_failed_unit_with_its_result() {
        let state =
            parse_state("LoadState=loaded\nActiveState=failed\nSubState=failed\nResult=oom-kill\n");

        assert!(state.is_failed());
        assert_eq!(state.result, "oom-kill");
    }

    #[test]
    fn should_read_a_unit_systemd_does_not_hold_as_absent() {
        let state = parse_state(
            "LoadState=not-found\nActiveState=inactive\nSubState=dead\nResult=success\n",
        );

        assert!(!state.is_loaded);
        assert!(!state.is_running());
        assert!(!state.is_failed());
    }
}
