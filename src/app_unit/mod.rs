//! The app of an instance (the `run` key) as a transient systemd user unit.
//! systemd is the supervisor: devslot starts the unit, reads its state, stops
//! it, and never stays resident. The unit belongs to the instance, not to the
//! session that started it.

mod cgroup;
mod fingerprint;
mod path;
mod systemd;
#[cfg(test)]
pub mod testing;

use std::fmt::{self, Write as _};
use std::path::PathBuf;

use sha2::{Digest, Sha256};
use thiserror::Error;

pub use cgroup::{SYSTEM_CGROUP_ROOT, belongs_to_unit, kill_unit_by_cgroup};
pub use fingerprint::{fingerprint_of, forget_fingerprint, read_fingerprint, record_fingerprint};
pub use path::{PathSources, mise_data_directory_from_environment};
pub use systemd::{JOURNALCTL_VARIABLE, SYSTEMD_RUN_VARIABLE, SystemdUserManager, program_from};

/// The slice that holds every app unit, so one memory ceiling covers them all.
pub const SLICE: &str = "devslot.slice";
/// The default memory ceiling of one app.
pub const DEFAULT_MEMORY_MAX: &str = "25%";
/// The default memory ceiling of every app together.
pub const DEFAULT_MEMORY_MAX_TOTAL: &str = "60%";
/// How many lines of the journal `ds logs` shows by default.
pub const DEFAULT_LOG_LINES: u32 = 100;
/// How many lines of the journal are shown when the app failed at start.
pub const FAILURE_LOG_LINES: u32 = 20;

const UNIT_PREFIX: &str = "devslot-app-";
const UNIT_SUFFIX: &str = ".service";
const MAX_INSTANCE_PART: usize = 200;
const HASH_CHARACTERS: usize = 8;

/// The lowercase hexadecimal text of `bytes`.
pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// The name of the unit of the instance `instance`: always the same for the
/// same instance, so the name works as a lock. A very long name is cut and
/// ends with the start of its SHA-256.
pub fn unit_name(instance: &str) -> String {
    if instance.len() <= MAX_INSTANCE_PART {
        return format!("{UNIT_PREFIX}{instance}{UNIT_SUFFIX}");
    }
    let digest = Sha256::digest(instance.as_bytes());
    let hash: String = hex(&digest).chars().take(HASH_CHARACTERS).collect();
    let kept: String = instance.chars().take(MAX_INSTANCE_PART).collect();
    format!("{UNIT_PREFIX}{kept}-{hash}{UNIT_SUFFIX}")
}

/// Whether `unit` is named like the unit of an instance of devslot.
pub fn is_app_unit(unit: &str) -> bool {
    unit.starts_with(UNIT_PREFIX) && unit.ends_with(UNIT_SUFFIX)
}

/// Whether `value` is a memory ceiling systemd accepts for `MemoryMax`: a
/// percentage of the RAM from 1 to 100, or a size in bytes with an optional
/// K, M, G or T suffix.
pub fn check_memory_limit(value: &str) -> Result<(), &'static str> {
    const INVALID: &str = "must be a percentage such as 25% or a size such as 2G";
    if let Some(percentage) = value.strip_suffix('%') {
        let is_valid = percentage
            .parse::<u8>()
            .is_ok_and(|percent| (1..=100).contains(&percent));
        return if is_valid { Ok(()) } else { Err(INVALID) };
    }
    let digits = value.strip_suffix(['K', 'M', 'G', 'T']).unwrap_or(value);
    let is_number = !digits.is_empty()
        && digits.chars().all(|character| character.is_ascii_digit())
        && digits.parse::<u64>().is_ok_and(|size| size > 0);
    if is_number { Ok(()) } else { Err(INVALID) }
}

/// What starts the unit of an app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitSpec {
    /// The name of the unit.
    pub unit: String,
    /// The name of the instance: the argument of the hidden launch command.
    pub instance: String,
    /// The `ds` that the unit runs.
    pub executable: PathBuf,
    /// The checkout: the working directory of the unit.
    pub working_directory: PathBuf,
    /// The memory ceiling of the app.
    pub memory_max: String,
    /// The `PATH` of the unit.
    pub path: String,
    /// The variables that tell the launch command where the registry is
    /// (`XDG_CONFIG_HOME`, `XDG_STATE_HOME`), when the caller set them: the
    /// user manager does not know them.
    pub registry_locations: Vec<(String, String)>,
}

/// What starts a service that belongs to devslot itself and not to an app: it
/// sits outside the app slice, so the memory ceilings of the apps never apply to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSpec {
    /// The name of the unit.
    pub unit: String,
    /// What the unit is, for `systemctl status`.
    pub description: String,
    /// The program and its arguments.
    pub command: Vec<String>,
    /// The variables the program needs, name and value.
    pub environment: Vec<(String, String)>,
}

/// Where a unit is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveState {
    /// Running.
    Active,
    /// Starting.
    Activating,
    /// Stopping.
    Deactivating,
    /// Ended on an error, kept until reset or restarted.
    Failed,
    /// Not running.
    Inactive,
}

/// What systemd says about a unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitState {
    /// Whether systemd holds the unit (a stopped unit that did not fail is dropped).
    pub is_loaded: bool,
    /// Where the unit is in its life.
    pub active: ActiveState,
    /// How the unit ended: `success`, `exit-code`, `oom-kill`...
    pub result: String,
}

impl UnitState {
    /// A unit systemd does not hold.
    pub fn absent() -> Self {
        Self {
            is_loaded: false,
            active: ActiveState::Inactive,
            result: "success".to_owned(),
        }
    }

    /// Whether the app runs or is starting.
    pub const fn is_running(&self) -> bool {
        matches!(self.active, ActiveState::Active | ActiveState::Activating)
    }

    /// Whether the unit ended on an error and was not reset.
    pub const fn is_failed(&self) -> bool {
        matches!(self.active, ActiveState::Failed)
    }
}

/// What systemd says about a unit, for `ds ls`: its state with when it last
/// changed and what it holds in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitDetails {
    /// The state of the unit.
    pub state: UnitState,
    /// When the unit last changed state, in seconds since the Unix epoch;
    /// `None` when systemd does not hold the unit.
    pub since: Option<u64>,
    /// The memory the unit holds; `None` when systemd does not tell.
    pub memory_bytes: Option<u64>,
    /// The exit status of the main process, when it exited.
    pub exit_status: Option<i32>,
}

impl UnitDetails {
    /// A unit systemd does not hold.
    pub fn absent() -> Self {
        Self {
            state: UnitState::absent(),
            since: None,
            memory_bytes: None,
            exit_status: None,
        }
    }
}

/// How starting a unit ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartOutcome {
    /// The unit was created and started.
    Started,
    /// A unit of that name is already loaded: somebody else started it.
    AlreadyLoaded,
}

/// Why systemd could not be asked.
#[derive(Debug, Error)]
pub enum UnitError {
    /// A systemd command could not run or refused.
    #[error("{program} failed: {message}")]
    Command {
        /// The program.
        program: &'static str,
        /// What it said, or why it did not run.
        message: String,
    },
}

/// What devslot asks of the systemd user manager.
pub trait UnitManager {
    /// Whether the user manager answers from this process.
    fn is_reachable(&self) -> bool;

    /// Creates and starts the unit of `spec`.
    fn start(&self, spec: &UnitSpec) -> Result<StartOutcome, UnitError>;

    /// The state of `unit`; absent when systemd does not hold it.
    fn state(&self, unit: &str) -> Result<UnitState, UnitError>;

    /// The details of `units`, in the same order, from one question to systemd.
    /// A unit systemd does not hold is absent, not an error.
    fn details(&self, units: &[String]) -> Result<Vec<UnitDetails>, UnitError>;

    /// Stops `unit` when it is loaded, then clears its failed mark, so a
    /// normal stop never reads as a crash. Nothing to do when it is absent.
    fn stop(&self, unit: &str) -> Result<(), UnitError>;

    /// Clears the failed mark of `unit` so its name can be used again.
    fn reset_failed(&self, unit: &str) -> Result<(), UnitError>;

    /// Sets the memory ceiling of the slice that holds every app.
    fn limit_total_memory(&self, value: &str) -> Result<(), UnitError>;

    /// The names of the app units systemd holds.
    fn app_units(&self) -> Result<Vec<String>, UnitError>;

    /// The `PATH` of the user manager itself, when it can be read.
    fn manager_path(&self) -> Option<String>;

    /// The last `lines` lines the unit wrote to the journal; empty when unreadable.
    fn recent_logs(&self, unit: &str, lines: u32) -> String;
}

/// Why the app of an instance could not be stopped.
#[derive(Debug, Error)]
pub enum AppStopError {
    /// The user manager refused.
    #[error(transparent)]
    Unit(#[from] UnitError),
    /// Without a user manager, the cgroup of the unit could not be read or killed.
    #[error("cannot stop the processes of {unit} through {path}: {source}")]
    Cgroup {
        /// The unit.
        unit: String,
        /// The cgroup folder.
        path: PathBuf,
        /// The underlying error.
        source: std::io::Error,
    },
}

/// Stops the app of the instance `instance`: through the user manager, or,
/// when none is reachable, by killing the cgroup of its unit. Nothing runs is
/// a success.
pub fn stop_app(
    manager: &dyn UnitManager,
    cgroup_root: &std::path::Path,
    instance: &str,
) -> Result<(), AppStopError> {
    let unit = unit_name(instance);
    if manager.is_reachable() {
        return Ok(manager.stop(&unit)?);
    }
    kill_unit_by_cgroup(cgroup_root, rustix::process::getuid().as_raw(), &unit)
        .map_err(|(path, source)| AppStopError::Cgroup { unit, path, source })
}

impl fmt::Display for ActiveState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Active => "active",
            Self::Activating => "activating",
            Self::Deactivating => "deactivating",
            Self::Failed => "failed",
            Self::Inactive => "inactive",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_name_the_unit_after_the_instance() {
        assert_eq!(unit_name("app-3f2a"), "devslot-app-app-3f2a.service");
    }

    #[test]
    fn should_cut_a_long_instance_name_and_end_with_a_hash() {
        let name = unit_name(&"a".repeat(300));

        assert_eq!(
            name.len(),
            UNIT_PREFIX.len() + 200 + 1 + 8 + UNIT_SUFFIX.len()
        );
        assert!(name.starts_with("devslot-app-aaaa"));
        assert!(is_app_unit(&name));
    }

    #[test]
    fn should_give_two_long_names_that_share_their_start_different_units() {
        let first = unit_name(&format!("{}x", "a".repeat(300)));
        let second = unit_name(&format!("{}y", "a".repeat(300)));

        assert_ne!(first, second);
    }

    #[test]
    fn should_recognize_only_the_units_of_devslot_apps() {
        assert!(is_app_unit("devslot-app-x.service"));
        assert!(!is_app_unit("devslot-app-x.timer"));
        assert!(!is_app_unit("ssh.service"));
    }

    #[test]
    fn should_accept_a_percentage_or_a_size_as_a_memory_limit() {
        for value in ["25%", "100%", "1%", "4G", "512M", "1048576", "2T", "64K"] {
            assert_eq!(check_memory_limit(value), Ok(()), "{value}");
        }
    }

    #[test]
    fn should_refuse_a_value_that_is_not_a_memory_limit() {
        for value in [
            "", "0%", "101%", "%", "-1", "1.5G", "G", "0", "infinity", "25 %", "10GB",
        ] {
            assert!(check_memory_limit(value).is_err(), "{value}");
        }
    }
}
