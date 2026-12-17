#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The web interface server, run as `ds internal ui-serve` against the fake
//! docker and a fake `systemd-run` that locks a scope name like systemd does.

mod support;

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use support::{Machine, Project, TEST_SLOTS};

const FAKE_UI_SCOPE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/support/fake-ui-scope.sh"
);
const WAIT_LIMIT: Duration = Duration::from_secs(20);
const POLL_INTERVAL: Duration = Duration::from_millis(50);
const SLOW_DOCKER_SECONDS: &str = "2";
const PROC_TCP: &str = "/proc/net/tcp";
const LOOPBACK_HEX: &str = "0100007F";
const LISTEN_STATE_HEX: &str = "0A";

struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Answer {
    fn envelope(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|_| panic!("not JSON: {}", self.body))
    }

    fn error(&self) -> Value {
        self.envelope()["error"].clone()
    }

    fn has_header_starting_with(&self, prefix: &str) -> bool {
        self.headers
            .iter()
            .any(|(name, _)| name.starts_with(prefix))
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, value)| value.as_str())
    }
}

struct Server {
    child: Child,
    port: u16,
    project: Project,
    scope_state: PathBuf,
}

impl Server {
    fn start() -> Self {
        Self::start_with(Project::empty(), &[])
    }

    fn start_with(project: Project, environment: &[(&str, &str)]) -> Self {
        let port = free_port();
        let machine = Arc::clone(project.machine());
        machine.write_global_config(&format!("{TEST_SLOTS}[ui]\nport = {port}\n"));
        let scope_state = machine.scratch_path("scopes");
        let command = server_command(&project, &scope_state, environment);
        Self::spawn(command, port, project, scope_state)
    }

    fn spawn(mut command: Command, port: u16, project: Project, scope_state: PathBuf) -> Self {
        let child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let server = Self {
            child,
            port,
            project,
            scope_state,
        };
        wait_until(
            || TcpStream::connect(server.address()).is_ok(),
            "the server to listen",
        );
        server
    }

    fn address(&self) -> SocketAddr {
        SocketAddr::from((Ipv4Addr::LOCALHOST, self.port))
    }

    fn actions_directory(&self) -> PathBuf {
        self.project.machine().state_directory().join("ui/actions")
    }

    fn headers(&self) -> Vec<(String, String)> {
        vec![
            ("Host".to_owned(), format!("localhost:{}", self.port)),
            ("X-Devslot-UI".to_owned(), "1".to_owned()),
        ]
    }

    fn post_headers(&self) -> Vec<(String, String)> {
        let mut headers = self.headers();
        headers.push((
            "Origin".to_owned(),
            format!("http://localhost:{}", self.port),
        ));
        headers
    }

    fn get(&self, target: &str) -> Answer {
        self.send("GET", target, &self.headers())
    }

    fn post(&self, target: &str) -> Answer {
        self.send("POST", target, &self.post_headers())
    }

    fn send(&self, method: &str, target: &str, headers: &[(String, String)]) -> Answer {
        let mut text = format!("{method} {target} HTTP/1.1\r\n");
        for (name, value) in headers {
            writeln!(text, "{name}: {value}\r").unwrap();
        }
        text.push_str("Connection: close\r\n\r\n");
        exchange(self.address(), text.as_bytes())
    }

    fn without(headers: Vec<(String, String)>, name: &str) -> Vec<(String, String)> {
        headers
            .into_iter()
            .filter(|(candidate, _)| candidate != name)
            .collect()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn server_command(project: &Project, scope_state: &Path, environment: &[(&str, &str)]) -> Command {
    let scope_state = scope_state.to_str().unwrap();
    let mut variables = vec![
        ("DEVSLOT_SYSTEMD_RUN", FAKE_UI_SCOPE),
        ("SCOPE_FAKE_STATE", scope_state),
    ];
    variables.extend_from_slice(environment);
    project.command(&["internal", "ui-serve"], &variables)
}

fn free_port() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn wait_until(mut condition: impl FnMut() -> bool, what: &str) {
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        if condition() {
            return;
        }
        thread::sleep(POLL_INTERVAL);
    }
    panic!("timed out waiting for {what}");
}

fn exchange(address: SocketAddr, request: &[u8]) -> Answer {
    let mut stream = TcpStream::connect(address).unwrap();
    stream.set_read_timeout(Some(WAIT_LIMIT)).unwrap();
    let _ = stream.write_all(request);
    let mut bytes = Vec::new();
    let _ = stream.read_to_end(&mut bytes);
    parse_answer(&String::from_utf8_lossy(&bytes))
}

fn parse_answer(text: &str) -> Answer {
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text, ""));
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("no status line in {text:?}"));
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    Answer {
        status,
        headers,
        body: body.to_owned(),
    }
}

fn registered_instance(machine: &Arc<Machine>) -> (Project, String) {
    let project = Project::from_scenario_on(machine, "template");
    project.initialize_git(".env\n");
    let run = project.run(&["run", "--", "true"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    let info: Value = serde_json::from_str(&project.run(&["info", "--json"]).stdout).unwrap();
    let name = info["name"].as_str().unwrap().to_owned();
    (project, name)
}

fn server_with_instance(environment: &[(&str, &str)]) -> (Server, String) {
    let machine = Machine::with_test_slots();
    let (project, name) = registered_instance(&machine);
    (Server::start_with(project, environment), name)
}

fn listening_addresses(port: u16) -> Vec<String> {
    let table = std::fs::read_to_string(PROC_TCP).unwrap();
    let port_hex = format!(":{port:04X}");
    table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let columns: Vec<&str> = line.split_whitespace().collect();
            let local = columns.get(1)?;
            let state = columns.get(3)?;
            (local.ends_with(&port_hex) && *state == LISTEN_STATE_HEX)
                .then(|| local.trim_end_matches(&port_hex).to_owned())
        })
        .collect()
}

#[test]
fn should_listen_on_the_loopback_address_only() {
    let server = Server::start();

    assert_eq!(listening_addresses(server.port), vec![LOOPBACK_HEX]);
}

#[test]
fn should_answer_the_state_with_the_listing_when_the_headers_are_right() {
    let server = Server::start();

    let answer = server.get("/api/state");

    let envelope = answer.envelope();
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(envelope["ok"], true);
    let capabilities = envelope["result"]["listing"]["capabilities"]
        .as_array()
        .unwrap();
    assert!(capabilities.iter().any(|capability| capability == "ui"));
    assert_eq!(envelope["result"]["actions"], serde_json::json!([]));
}

#[test]
fn should_serve_the_page_with_a_content_security_policy_when_the_host_is_local() {
    let server = Server::start();

    let answer = server.send(
        "GET",
        "/",
        &[("Host".to_owned(), format!("localhost:{}", server.port))],
    );

    assert_eq!(answer.status, 200);
    assert!(
        answer
            .header("content-type")
            .unwrap()
            .starts_with("text/html")
    );
    assert!(
        answer
            .header("content-security-policy")
            .unwrap()
            .contains("default-src 'self'")
    );
    assert!(answer.body.contains("<html"));
}

#[test]
fn should_refuse_with_403_when_the_host_is_not_a_local_name() {
    let server = Server::start();
    let mut headers = Server::without(server.headers(), "Host");
    headers.push(("Host".to_owned(), "evil.example".to_owned()));

    let answer = server.send("GET", "/api/state", &headers);

    assert_eq!(answer.status, 403);
    assert_eq!(answer.error(), "forbidden_host");
}

#[test]
fn should_refuse_with_403_when_a_get_has_no_ui_header() {
    let server = Server::start();
    let headers = Server::without(server.headers(), "X-Devslot-UI");

    let answer = server.send("GET", "/api/state", &headers);

    assert_eq!(answer.status, 403);
    assert_eq!(answer.error(), "missing_header");
}

#[test]
fn should_refuse_with_403_when_a_post_has_no_ui_header() {
    let server = Server::start();
    let headers = Server::without(server.post_headers(), "X-Devslot-UI");

    let answer = server.send("POST", "/api/instances/app-1/start", &headers);

    assert_eq!(answer.status, 403);
    assert_eq!(answer.error(), "missing_header");
}

#[test]
fn should_refuse_with_403_when_a_post_has_no_origin() {
    let server = Server::start();
    let headers = Server::without(server.post_headers(), "Origin");

    let answer = server.send("POST", "/api/instances/app-1/start", &headers);

    assert_eq!(answer.status, 403);
    assert_eq!(answer.error(), "forbidden_origin");
}

#[test]
fn should_refuse_with_403_when_a_post_comes_from_another_origin() {
    let server = Server::start();
    let mut headers = Server::without(server.post_headers(), "Origin");
    headers.push(("Origin".to_owned(), "http://evil.example".to_owned()));

    let answer = server.send("POST", "/api/instances/app-1/start", &headers);

    assert_eq!(answer.status, 403);
    assert_eq!(answer.error(), "forbidden_origin");
}

#[test]
fn should_refuse_with_403_when_the_request_is_cross_site() {
    let server = Server::start();
    let mut headers = server.headers();
    headers.push(("Sec-Fetch-Site".to_owned(), "cross-site".to_owned()));

    let answer = server.send("GET", "/api/state", &headers);

    assert_eq!(answer.status, 403);
}

#[test]
fn should_accept_a_request_marked_same_origin_or_user_initiated() {
    let server = Server::start();
    for site in ["same-origin", "none"] {
        let mut headers = server.headers();
        headers.push(("Sec-Fetch-Site".to_owned(), site.to_owned()));

        let answer = server.send("GET", "/api/state", &headers);

        assert_eq!(answer.status, 200, "{site}: {}", answer.body);
    }
}

#[test]
fn should_never_send_a_cors_header_whatever_the_answer() {
    let server = Server::start();
    let allowed = server.get("/api/state");
    let refused = server.send(
        "GET",
        "/api/state",
        &[("Host".to_owned(), "evil.example".to_owned())],
    );
    let unknown = server.get("/api/unknown");

    for answer in [allowed, refused, unknown] {
        assert!(!answer.has_header_starting_with("access-control-"));
    }
}

#[test]
fn should_answer_405_when_the_method_is_options() {
    let server = Server::start();

    let answer = server.send("OPTIONS", "/api/state", &server.headers());

    assert_eq!(answer.status, 405);
    assert!(!answer.has_header_starting_with("access-control-"));
}

#[test]
fn should_answer_400_when_the_instance_name_is_not_a_plain_name() {
    let server = Server::start();
    for name in ["..%2Fx", "../x", "--force", "%2D%2Dforce", "A", "-x"] {
        let answer = server.post(&format!("/api/instances/{name}/start"));

        assert_eq!(answer.status, 400, "{name}: {}", answer.body);
    }
}

#[test]
fn should_answer_400_when_the_target_carries_a_query_string() {
    let server = Server::start();

    let answer = server.get("/api/state?force=1");

    assert_eq!(answer.status, 400);
}

#[test]
fn should_answer_413_when_the_request_is_longer_than_8_kib() {
    let server = Server::start();
    let mut headers = server.headers();
    headers.push(("X-Padding".to_owned(), "a".repeat(9 * 1024)));

    let answer = server.send("GET", "/api/state", &headers);

    assert_eq!(answer.status, 413);
}

#[test]
fn should_answer_404_when_the_route_does_not_exist() {
    let server = Server::start();

    let answer = server.get("/api/nothing");

    assert_eq!(answer.status, 404);
    assert_eq!(answer.error(), "not_found");
}

#[test]
fn should_run_the_start_action_and_answer_its_exit_code_when_the_instance_is_known() {
    let (server, name) = server_with_instance(&[]);

    let answer = server.post(&format!("/api/instances/{name}/start"));

    let envelope = answer.envelope();
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(envelope["ok"], true);
    assert_eq!(envelope["exit_code"], 0);
    assert!(
        server
            .actions_directory()
            .join(format!("{name}.result.json"))
            .exists()
    );
}

#[test]
fn should_answer_404_when_the_instance_of_an_action_does_not_exist() {
    let server = Server::start();

    let answer = server.post("/api/instances/app-unknown/start");

    assert_eq!(answer.status, 404, "{}", answer.body);
    assert_eq!(answer.envelope()["ok"], false);
}

fn start_in_background(server: &Server, name: &str) -> thread::JoinHandle<Answer> {
    let address = server.address();
    let request = format!(
        "POST /api/instances/{name}/start HTTP/1.1\r\nHost: localhost:{port}\r\nX-Devslot-UI: 1\r\nOrigin: http://localhost:{port}\r\nConnection: close\r\n\r\n",
        port = server.port
    );
    thread::spawn(move || exchange(address, request.as_bytes()))
}

fn wait_for_running_file(server: &Server, name: &str) {
    let running = server
        .actions_directory()
        .join(format!("{name}.running.json"));
    wait_until(|| running.exists(), "the action to run");
}

#[test]
fn should_answer_409_instance_busy_and_list_the_action_when_a_second_one_starts_on_the_instance() {
    let (server, name) = server_with_instance(&[("DOCKER_FAKE_SLEEP", SLOW_DOCKER_SECONDS)]);
    let first = start_in_background(&server, &name);
    wait_for_running_file(&server, &name);

    let second = server.post(&format!("/api/instances/{name}/start"));
    let state = server.get("/api/state").envelope();

    assert_eq!(second.status, 409, "{}", second.body);
    assert_eq!(second.error(), "instance_busy");
    let actions = state["result"]["actions"].as_array().unwrap();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0]["instance"], name.as_str());
    assert_eq!(actions[0]["action"], "start");
    assert_eq!(first.join().unwrap().status, 200);
}

#[test]
fn should_let_the_action_finish_and_keep_its_result_when_the_server_is_killed_during_it() {
    let (mut server, name) = server_with_instance(&[("DOCKER_FAKE_SLEEP", SLOW_DOCKER_SECONDS)]);
    let waiting = start_in_background(&server, &name);
    wait_for_running_file(&server, &name);

    server.child.kill().unwrap();
    server.child.wait().unwrap();
    let _ = waiting.join();

    let result = server
        .actions_directory()
        .join(format!("{name}.result.json"));
    wait_until(
        || result.exists(),
        "the action to finish after the server died",
    );
    let file: Value = serde_json::from_str(&std::fs::read_to_string(result).unwrap()).unwrap();
    assert_eq!(file["action"], "start");
    assert_eq!(file["exit_code"], 0);
    let status = server.project.run(&["ui", "status"]);
    assert!(
        status
            .stdout
            .contains(&format!("action: {name} start finished")),
        "{}",
        status.stdout
    );
}

fn copied_server(project: &Project) -> (tempfile::TempDir, Command) {
    let folder = tempfile::tempdir().unwrap();
    let copy = folder.path().join("ds");
    std::fs::copy(env!("CARGO_BIN_EXE_ds"), &copy).unwrap();
    let original = project.command(&["internal", "ui-serve"], &[]);
    let mut command = Command::new(&copy);
    command.args(["internal", "ui-serve"]).env_clear();
    for (name, value) in original.get_envs() {
        if let Some(value) = value {
            command.env(name, value);
        }
    }
    (folder, command)
}

#[test]
fn should_answer_503_outdated_to_an_action_and_still_read_when_the_binary_was_replaced() {
    let machine = Machine::with_test_slots();
    let (project, name) = registered_instance(&machine);
    let port = free_port();
    machine.write_global_config(&format!("{TEST_SLOTS}[ui]\nport = {port}\n"));
    let (folder, mut command) = copied_server(&project);
    command
        .env("DEVSLOT_SYSTEMD_RUN", FAKE_UI_SCOPE)
        .env("SCOPE_FAKE_STATE", machine.scratch_path("scopes"));
    let server = Server::spawn(command, port, project, machine.scratch_path("scopes"));
    std::fs::remove_file(folder.path().join("ds")).unwrap();

    let action = server.post(&format!("/api/instances/{name}/start"));
    let state = server.get("/api/state");

    assert_eq!(action.status, 503, "{}", action.body);
    assert_eq!(action.error(), "outdated");
    assert!(
        action.envelope()["output"]
            .as_str()
            .unwrap()
            .contains("ds ui stop && ds ui start")
    );
    assert_eq!(state.status, 200, "{}", state.body);
}

#[test]
fn should_not_answer_409_to_another_instance_when_one_instance_is_busy() {
    let (server, name) = server_with_instance(&[("DOCKER_FAKE_SLEEP", SLOW_DOCKER_SECONDS)]);
    let first = start_in_background(&server, &name);
    wait_for_running_file(&server, &name);

    let other = server.post("/api/instances/app-other/start");

    assert_eq!(other.status, 404, "{}", other.body);
    assert!(
        server
            .scope_state
            .join(format!("devslot-ui-action-{name}"))
            .exists()
    );
    assert_eq!(first.join().unwrap().status, 200);
}
