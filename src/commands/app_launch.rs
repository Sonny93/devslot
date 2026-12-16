//! Starting the app of an instance as a systemd user unit and waiting until it
//! answers, fails or has run long enough to be called started.

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use crate::app_unit::{
    FAILURE_LOG_LINES, StartOutcome, UnitManager, UnitSpec, record_fingerprint, unit_name,
};
use crate::cli::exit_code;
use crate::error::ToolError;

const POLL_INTERVAL: Duration = Duration::from_millis(250);
const STATE_INTERVAL: Duration = Duration::from_secs(1);
const PORT_TIMEOUT: Duration = Duration::from_secs(60);
const FAILURE_WATCH: Duration = Duration::from_secs(3);

/// Whether something listens on a TCP port of this machine.
pub trait ListeningPorts {
    /// Whether a socket listens on `port`, on IPv4 or IPv6.
    fn is_listening(&self, port: u16) -> bool;
}

/// The listeners read from `/proc/net`.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemListeningPorts;

impl ListeningPorts for SystemListeningPorts {
    fn is_listening(&self, port: u16) -> bool {
        crate::instance_processes::is_listening(port)
    }
}

/// How long `ds up` waits for the app.
#[derive(Debug, Clone, Copy)]
pub struct Waiting {
    /// How long a web port may take to listen.
    pub port_timeout: Duration,
    /// How long an app without a web port is watched for an immediate failure.
    pub failure_watch: Duration,
    /// The time between two looks at the listening ports.
    pub poll_interval: Duration,
    /// The time between two questions to systemd about the unit.
    pub state_interval: Duration,
}

impl Default for Waiting {
    fn default() -> Self {
        Self {
            port_timeout: PORT_TIMEOUT,
            failure_watch: FAILURE_WATCH,
            poll_interval: POLL_INTERVAL,
            state_interval: STATE_INTERVAL,
        }
    }
}

/// What starting the app of an instance needs.
pub struct AppLaunch<'a> {
    /// The unit specification.
    pub spec: UnitSpec,
    /// The `run` key.
    pub run: &'a str,
    /// The file that gave the `run` key.
    pub run_origin: &'a str,
    /// The web port the app listens on, when `[web] port` names one.
    pub web_port: Option<u16>,
    /// The memory ceiling of every app together.
    pub memory_max_total: &'a str,
    /// What the app is started with, for `ds up` to tell a stale start.
    pub fingerprint: &'a str,
    /// Where the fingerprints are kept.
    pub state_directory: &'a Path,
    /// Whether to skip waiting for the app (`--no-wait`).
    pub is_wait_skipped: bool,
}

/// How the wait for the app ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Listening,
    StillStarting,
    Stable,
    Failed,
}

/// Starts the app, or says it already runs. Returns the exit code.
pub fn launch_app(
    manager: &dyn UnitManager,
    listeners: &dyn ListeningPorts,
    waiting: Waiting,
    app: &AppLaunch<'_>,
) -> Result<u8, ToolError> {
    let unit = &app.spec.unit;
    let state = manager.state(unit)?;
    if state.is_running() {
        report_running(app, state_fingerprint(app).as_deref());
        return Ok(exit_code::SUCCESS);
    }
    if state.is_failed() {
        manager.reset_failed(unit)?;
    }
    manager.limit_total_memory(app.memory_max_total)?;
    if manager.start(&app.spec)? == StartOutcome::AlreadyLoaded {
        return settle_race(manager, app);
    }
    if let Err(error) = record_fingerprint(app.state_directory, &app.spec.instance, app.fingerprint)
    {
        eprintln!("ds: warning: cannot keep the fingerprint of the app: {error}");
    }
    eprintln!(
        "ds: running {} (from {}) in the background as {unit}",
        app.run, app.run_origin
    );
    if app.is_wait_skipped {
        return Ok(exit_code::SUCCESS);
    }
    let outcome = wait_for_app(manager, listeners, waiting, app)?;
    Ok(report_outcome(manager, app, outcome))
}

fn state_fingerprint(app: &AppLaunch<'_>) -> Option<String> {
    crate::app_unit::read_fingerprint(app.state_directory, &app.spec.instance)
}

fn report_running(app: &AppLaunch<'_>, recorded: Option<&str>) {
    let instance = &app.spec.instance;
    if recorded.is_some_and(|known| known != app.fingerprint) {
        eprintln!("ds: the app of {instance} is running with an older configuration: ds restart");
        return;
    }
    eprintln!("ds: the app of {instance} is already running");
}

/// Another `ds up` won the race for the name of the unit: say so.
fn settle_race(manager: &dyn UnitManager, app: &AppLaunch<'_>) -> Result<u8, ToolError> {
    if manager.state(&app.spec.unit)?.is_running() {
        report_running(app, state_fingerprint(app).as_deref());
        return Ok(exit_code::SUCCESS);
    }
    eprintln!(
        "ds: error: the unit {} exists but does not run; ds down, then ds up",
        app.spec.unit
    );
    Ok(exit_code::ERROR)
}

fn wait_for_app(
    manager: &dyn UnitManager,
    listeners: &dyn ListeningPorts,
    waiting: Waiting,
    app: &AppLaunch<'_>,
) -> Result<Wait, ToolError> {
    let limit = if app.web_port.is_some() {
        waiting.port_timeout
    } else {
        waiting.failure_watch
    };
    let started = Instant::now();
    let mut last_state_check: Option<Instant> = None;
    loop {
        let is_listening = app
            .web_port
            .is_some_and(|port| listeners.is_listening(port));
        let is_time_up = started.elapsed() >= limit;
        let is_state_due =
            last_state_check.is_none_or(|checked| checked.elapsed() >= waiting.state_interval);
        if is_listening || is_time_up || is_state_due {
            if !manager.state(&app.spec.unit)?.is_running() {
                return Ok(Wait::Failed);
            }
            last_state_check = Some(Instant::now());
        }
        if is_listening {
            return Ok(Wait::Listening);
        }
        if is_time_up {
            return Ok(if app.web_port.is_some() {
                Wait::StillStarting
            } else {
                Wait::Stable
            });
        }
        thread::sleep(waiting.poll_interval);
    }
}

fn report_outcome(manager: &dyn UnitManager, app: &AppLaunch<'_>, outcome: Wait) -> u8 {
    let instance = &app.spec.instance;
    match outcome {
        Wait::Listening => {
            eprintln!("ds: the app of {instance} answers on its web port");
            exit_code::SUCCESS
        }
        Wait::Stable => {
            eprintln!("ds: the app of {instance} is running; ds logs -f follows it");
            exit_code::SUCCESS
        }
        Wait::StillStarting => {
            eprintln!("ds: the app of {instance} is still starting; ds logs -f follows it");
            exit_code::SUCCESS
        }
        Wait::Failed => {
            eprintln!("ds: error: the app of {instance} stopped right after it started:");
            let logs = manager.recent_logs(&app.spec.unit, FAILURE_LOG_LINES);
            eprint!("{logs}");
            exit_code::APP_FAILED
        }
    }
}

/// The name of the unit of `instance`.
pub fn unit_of(instance: &str) -> String {
    unit_name(instance)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;

    use super::*;
    use crate::app_unit::ActiveState;
    use crate::app_unit::testing::FakeUnits;

    const INSTANCE: &str = "app-3f2a";

    struct Listening(RefCell<Vec<u16>>);

    impl ListeningPorts for Listening {
        fn is_listening(&self, port: u16) -> bool {
            self.0.borrow().contains(&port)
        }
    }

    fn nobody() -> Listening {
        Listening(RefCell::new(Vec::new()))
    }

    fn quick() -> Waiting {
        Waiting {
            port_timeout: Duration::from_millis(30),
            failure_watch: Duration::from_millis(30),
            poll_interval: Duration::from_millis(5),
            state_interval: Duration::from_millis(10),
        }
    }

    fn launch(
        manager: &FakeUnits,
        listeners: &Listening,
        web_port: Option<u16>,
        state_directory: &Path,
    ) -> u8 {
        let app = AppLaunch {
            spec: UnitSpec {
                unit: unit_name(INSTANCE),
                instance: INSTANCE.to_owned(),
                executable: PathBuf::from("/usr/bin/ds"),
                working_directory: PathBuf::from("/work/app"),
                memory_max: "25%".to_owned(),
                path: "/usr/bin".to_owned(),
                registry_locations: Vec::new(),
            },
            run: "pnpm dev",
            run_origin: "devslot.toml",
            web_port,
            memory_max_total: "60%",
            fingerprint: "fp-new",
            state_directory,
            is_wait_skipped: false,
        };
        launch_app(manager, listeners, quick(), &app).unwrap()
    }

    #[test]
    fn should_start_the_unit_with_the_total_ceiling_set_first_and_succeed_when_the_app_stays_up() {
        let manager = FakeUnits::default();
        let state = tempfile::tempdir().unwrap();

        let code = launch(&manager, &nobody(), None, state.path());

        assert_eq!(code, 0);
        assert_eq!(
            manager.calls(),
            vec![
                "limit-total 60%".to_owned(),
                format!("start {}", unit_name(INSTANCE))
            ]
        );
    }

    #[test]
    fn should_succeed_as_soon_as_the_web_port_listens() {
        let manager = FakeUnits::default();
        let state = tempfile::tempdir().unwrap();

        let code = launch(
            &manager,
            &Listening(RefCell::new(vec![20050])),
            Some(20050),
            state.path(),
        );

        assert_eq!(code, 0);
    }

    #[test]
    fn should_succeed_when_the_web_port_is_slow_but_the_unit_still_runs() {
        let manager = FakeUnits::default();
        let state = tempfile::tempdir().unwrap();

        let code = launch(&manager, &nobody(), Some(20050), state.path());

        assert_eq!(code, 0);
    }

    #[test]
    fn should_exit_6_when_the_unit_fails_right_after_the_start() {
        let manager = FakeUnits::default()
            .starting_as(ActiveState::Failed)
            .with_logs("boom\n");
        let state = tempfile::tempdir().unwrap();

        let code = launch(&manager, &nobody(), Some(20050), state.path());

        assert_eq!(code, 6);
    }

    #[test]
    fn should_not_start_a_second_unit_when_the_app_already_runs() {
        let manager = FakeUnits::default().with_running(&unit_name(INSTANCE));
        let state = tempfile::tempdir().unwrap();

        let code = launch(&manager, &nobody(), None, state.path());

        assert_eq!(code, 0);
        assert_eq!(manager.calls(), Vec::<String>::new());
    }

    #[test]
    fn should_clear_a_failed_unit_before_starting_again() {
        let manager = FakeUnits::default().with_failed(&unit_name(INSTANCE));
        let state = tempfile::tempdir().unwrap();

        let code = launch(&manager, &nobody(), None, state.path());

        assert_eq!(code, 0);
        assert_eq!(
            manager.calls()[0],
            format!("reset-failed {}", unit_name(INSTANCE))
        );
    }

    #[test]
    fn should_keep_the_fingerprint_of_the_start() {
        let manager = FakeUnits::default();
        let state = tempfile::tempdir().unwrap();

        launch(&manager, &nobody(), None, state.path());

        assert_eq!(
            crate::app_unit::read_fingerprint(state.path(), INSTANCE).as_deref(),
            Some("fp-new")
        );
    }
}
