#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `ds ui start`, `stop` and `status`, and the `ui` key of `ds ls --json`,
//! against the fake systemd user manager.

mod support;

use std::net::{Ipv4Addr, TcpListener};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use support::{Project, TEST_SLOTS};

const EXIT_REFUSED: i32 = 1;
const EXIT_PORT_BUSY: i32 = 5;
const EXIT_NO_SYSTEMD: i32 = 7;
const WAIT_LIMIT: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_millis(20);

fn project_with_port(port: u16) -> Project {
    let project = Project::empty();
    project
        .machine()
        .write_global_config(&format!("{TEST_SLOTS}[ui]\nport = {port}\n"));
    project
}

fn free_port() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn unit_of(project: &Project) -> String {
    devslot::ui_unit::unit_name(&project.machine().state_directory())
}

fn listen_once_the_unit_is_started(
    project: &Project,
    port: u16,
) -> thread::JoinHandle<TcpListener> {
    let machine = std::sync::Arc::clone(project.machine());
    thread::spawn(move || {
        let deadline = Instant::now() + WAIT_LIMIT;
        while !machine
            .systemd_calls()
            .iter()
            .any(|call| call.contains("--unit=devslot-ui"))
        {
            assert!(Instant::now() < deadline, "the unit was never started");
            thread::sleep(POLL_INTERVAL);
        }
        TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap()
    })
}

#[test]
fn should_exit_7_when_the_systemd_user_manager_cannot_be_reached() {
    let project = project_with_port(free_port());

    let run = project.run_with(&["ui", "start"], &[("SYSTEMD_FAKE_UNREACHABLE", "1")]);

    assert_eq!(run.status, EXIT_NO_SYSTEMD, "{}", run.stderr);
    assert!(run.stderr.contains("systemd user manager"));
}

#[test]
fn should_exit_5_when_another_program_listens_on_the_port() {
    let foreign = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let project = project_with_port(foreign.local_addr().unwrap().port());

    let run = project.run(&["ui", "start"]);

    assert_eq!(run.status, EXIT_PORT_BUSY, "{}", run.stderr);
    assert!(run.stderr.contains("[ui] port"));
    assert!(
        !project
            .machine()
            .systemd_calls()
            .iter()
            .any(|call| call.contains("--unit="))
    );
}

#[test]
fn should_exit_1_when_an_isolated_state_folder_uses_the_port_of_the_real_server() {
    let port = free_port();
    let project = project_with_port(port);
    let home = project.machine().scratch_path("home");
    let real_config = home.join(".config/devslot/config.toml");
    std::fs::create_dir_all(real_config.parent().unwrap()).unwrap();
    std::fs::write(&real_config, format!("[ui]\nport = {port}\n")).unwrap();

    let run = project.run_with(&["ui", "start"], &[("HOME", home.to_str().unwrap())]);

    assert_eq!(run.status, EXIT_REFUSED, "{}", run.stderr);
    assert!(run.stderr.contains("port of the real server"));
    assert!(
        !project
            .machine()
            .systemd_calls()
            .iter()
            .any(|call| call.contains("--unit="))
    );
}

#[test]
fn should_start_the_unit_outside_the_slice_and_print_the_address_when_the_server_listens() {
    let port = free_port();
    let project = project_with_port(port);
    let listener = listen_once_the_unit_is_started(&project, port);

    let run = project.run(&["ui", "start"]);

    let _listening = listener.join().unwrap();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stdout.contains(&format!("http://localhost:{port}")));
    let calls = project.machine().systemd_calls();
    let started = calls
        .iter()
        .find(|call| call.contains("--unit=devslot-ui"))
        .unwrap();
    assert!(started.contains(&format!("--unit={}", unit_of(&project))));
    assert!(!started.contains("--slice"));
    assert!(started.contains("internal ui-serve"));
    assert!(started.contains("XDG_STATE_HOME="));
    assert!(started.contains("XDG_CONFIG_HOME="));
}

#[test]
fn should_exit_2_with_the_journal_command_when_the_server_never_listens() {
    let project = project_with_port(free_port());

    let run = project.run(&["ui", "start"]);

    assert_eq!(run.status, 2, "{}", run.stdout);
    assert!(run.stderr.contains("journalctl --user -u devslot-ui-"));
}

#[test]
fn should_say_it_runs_and_name_the_restart_command_when_a_server_of_another_setup_runs() {
    let project = project_with_port(free_port());
    project.machine().put_unit(&unit_of(&project), "active");

    let run = project.run(&["ui", "start"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stdout.contains("already runs"));
    assert!(run.stdout.contains("ds ui stop && ds ui start"));
    assert!(
        !project
            .machine()
            .systemd_calls()
            .iter()
            .any(|call| call.contains("--unit="))
    );
}

#[test]
fn should_stop_only_the_unit_of_the_server_when_it_runs() {
    let project = project_with_port(free_port());
    let unit = unit_of(&project);
    project.machine().put_unit(&unit, "active");
    project
        .machine()
        .put_unit("devslot-app-other.service", "active");

    let run = project.run(&["ui", "stop"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stdout.contains("actions it started keep running"));
    assert!(
        project
            .machine()
            .systemd_calls()
            .contains(&format!("--user stop {unit}"))
    );
    assert_eq!(
        project.machine().systemd_units(),
        vec![("devslot-app-other.service".to_owned(), "active".to_owned())]
    );
}

#[test]
fn should_exit_0_and_say_it_was_not_running_when_there_is_nothing_to_stop() {
    let project = project_with_port(free_port());

    let run = project.run(&["ui", "stop"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stdout.contains("was not running"));
}

#[test]
fn should_print_the_state_the_url_and_the_last_actions_when_asked_for_the_status() {
    let port = free_port();
    let project = project_with_port(port);
    project.machine().put_unit(&unit_of(&project), "active");
    let actions = project.machine().state_directory().join("ui/actions");
    std::fs::create_dir_all(&actions).unwrap();
    std::fs::write(
        actions.join("app-1.result.json"),
        r#"{"action":"start","exit_code":0,"finished_at":"2026-12-17T10:00:00Z","stdout":"","stderr":""}"#,
    )
    .unwrap();

    let run = project.run(&["ui", "status"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stdout.contains("state: running"));
    assert!(
        run.stdout
            .contains(&format!("url: http://localhost:{port}"))
    );
    assert!(
        run.stdout
            .contains("action: app-1 start finished at 2026-12-17T10:00:00Z with exit 0")
    );
}

#[test]
fn should_print_stopped_when_the_unit_does_not_exist() {
    let project = project_with_port(free_port());

    let run = project.run(&["ui", "status"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stdout.contains("state: stopped"));
}

fn listing_ui(project: &Project) -> Value {
    let run = project.run(&["ls", "--json"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    serde_json::from_str::<Value>(&run.stdout).unwrap()["ui"].clone()
}

#[test]
fn should_list_the_ui_as_running_with_its_port_and_url_when_the_unit_is_active() {
    let port = free_port();
    let project = project_with_port(port);
    project.machine().put_unit(&unit_of(&project), "active");

    let ui = listing_ui(&project);

    assert_eq!(ui["state"], "running");
    assert_eq!(ui["port"], port);
    assert_eq!(ui["url"], format!("http://localhost:{port}"));
}

#[test]
fn should_list_the_ui_as_stopped_when_the_unit_does_not_exist() {
    let project = project_with_port(free_port());

    let ui = listing_ui(&project);

    assert_eq!(ui["state"], "stopped");
}

#[test]
fn should_list_the_ui_capability_in_the_listing() {
    let project = project_with_port(free_port());

    let run = project.run(&["ls", "--json"]);

    let listing: Value = serde_json::from_str(&run.stdout).unwrap();
    assert!(
        listing["capabilities"]
            .as_array()
            .unwrap()
            .iter()
            .any(|capability| capability == "ui")
    );
}
