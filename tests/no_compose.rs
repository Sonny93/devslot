#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A checkout with a `devslot.toml` and no compose file: registered on its own
//! by the hooks like any devslot project, with no Docker call.

mod support;

use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;

use serde_json::json;
use support::{Machine, Project, Run, TEST_SLOTS};

const DECLARES_AN_APP: &str =
    "run = \"serve docs\"\n\n[ports]\nextra = [\"DOCS_PORT\"]\n\n[web]\nport = \"DOCS_PORT\"\n";
const BLOCK_START: &str = "# >>> devslot";
/// Its own range: the test that holds a port open must not take one the other
/// tests expect to be free.
const BUSY_PORT_SLOTS: &str = "[slots]\nfirst_port = 15000\nlast_port = 15999\nsize = 10\n";

fn project_with(devslot_toml: &str) -> Project {
    let project = Project::empty();
    project.write("devslot.toml", devslot_toml);
    project.initialize_git_and_commit(".env\n");
    project
}

/// Removes every compose file of the template, not only the dev one.
fn remove_compose_files(project: &Project) {
    for name in ["compose.yml", "dev.compose.yml"] {
        project.remove(name);
    }
}

fn ensure(project: &Project) -> Run {
    let run = project.run(&["ensure"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    run
}

fn assert_nothing_written(project: &Project) {
    assert!(!project.exists(".env"));
    assert_eq!(project.machine().instance_names(), Vec::<String>::new());
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_register_a_worktree_without_compose_when_the_hook_creates_it() {
    let main = project_with(DECLARES_AN_APP);
    let worktrees = tempfile::tempdir().unwrap();
    main.machine().write_global_config(&format!(
        "{TEST_SLOTS}[worktrees]\nroot = \"{}\"\n",
        worktrees.path().display()
    ));
    let input = json!({
        "session_id": "session",
        "transcript_path": "/tmp/transcript.jsonl",
        "hook_event_name": "WorktreeCreate",
        "cwd": main.path().canonicalize().unwrap(),
        "name": "feature-x",
    });

    let run = main.run_hook("worktree-create", &input.to_string(), &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    let env =
        std::fs::read_to_string(std::path::Path::new(run.stdout.trim()).join(".env")).unwrap();
    assert!(env.starts_with(BLOCK_START));
    assert!(env.contains("\nDOCS_PORT="));
    assert!(run.stderr.contains("with the devslot block only"));
    assert!(!run.stderr.contains("compose project is now"));
    assert_eq!(main.machine().instance_names().len(), 1);
    assert_eq!(main.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_create_a_private_env_holding_only_the_block_when_ensuring_without_any_source() {
    let project = project_with(DECLARES_AN_APP);

    ensure(&project);

    let mode = std::fs::metadata(project.path().join(".env"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(project.read(".env").starts_with(BLOCK_START));
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_write_nothing_on_the_second_pass_and_allocate_a_port_added_since() {
    let project = project_with(DECLARES_AN_APP);
    ensure(&project);
    let env = project.read(".env");
    let registry = project.machine().read_registry();

    let second = ensure(&project);

    assert_eq!(second.stderr, "");
    assert_eq!(project.read(".env"), env);
    assert_eq!(project.machine().read_registry(), registry);

    project.write(
        "devslot.toml",
        &DECLARES_AN_APP.replace("[\"DOCS_PORT\"]", "[\"DOCS_PORT\", \"API_PORT\"]"),
    );

    ensure(&project);

    assert!(project.read(".env").contains("\nAPI_PORT="));
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_write_nothing_when_the_configuration_declares_neither_app_nor_port() {
    let project = project_with("[land]\npush = false\n");

    ensure(&project);

    assert_nothing_written(&project);
}

#[test]
fn should_write_nothing_when_the_repository_has_neither_compose_nor_configuration() {
    let project = Project::empty();
    project.initialize_git_and_commit(".env\n");

    ensure(&project);

    assert_nothing_written(&project);
}

#[test]
fn should_write_nothing_when_the_checkout_was_removed() {
    let project = project_with(DECLARES_AN_APP);
    ensure(&project);
    let removal = project.run(&["rm", "--yes"]);
    assert_eq!(removal.status, 0, "{}", removal.stderr);
    let env = project.read(".env");

    ensure(&project);

    assert_eq!(project.read(".env"), env);
    assert_eq!(project.machine().instance_names(), Vec::<String>::new());
}

#[test]
fn should_write_nothing_when_the_checkout_is_outside_the_automatic_scope() {
    let project = project_with(DECLARES_AN_APP);
    project.machine().write_global_config(&format!(
        "{TEST_SLOTS}[auto]\nexclude = [\"{}\"]\n",
        project.path().canonicalize().unwrap().display()
    ));

    ensure(&project);

    assert_nothing_written(&project);
}

#[test]
fn should_write_nothing_when_the_worktree_guard_covers_the_main_checkout() {
    let project = project_with(DECLARES_AN_APP);
    project.machine().write_global_config(&format!(
        "{TEST_SLOTS}[worktrees]\nrequire = [\"{}\"]\n",
        project.path().canonicalize().unwrap().display()
    ));

    ensure(&project);

    assert_nothing_written(&project);
}

#[test]
fn should_refuse_to_create_an_env_git_does_not_ignore() {
    let project = Project::empty();
    project.write("devslot.toml", DECLARES_AN_APP);
    project.initialize_git_and_commit("");

    let run = project.run(&["ensure"]);

    assert!(!project.exists(".env"), "{}", run.stderr);
    assert!(
        format!("{}{}", run.stdout, run.stderr).contains("add .env to .gitignore"),
        "{}",
        run.stderr
    );
}

#[test]
fn should_refuse_to_create_an_env_when_the_example_is_a_symlink() {
    let project = project_with(DECLARES_AN_APP);
    let outside = project.machine().write_scratch("secret", "A=1\n");
    std::os::unix::fs::symlink(outside, project.path().join(".env.example")).unwrap();

    let run = project.run(&["ensure"]);

    assert!(!project.exists(".env"), "{}", run.stderr);
    assert_eq!(project.machine().instance_names(), Vec::<String>::new());
}

#[test]
fn should_leave_the_entry_alone_when_the_compose_of_a_registered_checkout_disappears() {
    let project = Project::from_scenario("template");
    project.write("devslot.toml", "run = \"serve\"\n");
    project.initialize_git_and_commit(".env\n");
    ensure(&project);
    let registry = project.machine().read_registry();
    let env = project.read(".env");
    remove_compose_files(&project);
    project.machine().clear_docker_log();

    ensure(&project);

    assert_eq!(project.machine().read_registry(), registry);
    assert_eq!(project.read(".env"), env);
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_leave_a_neighbouring_instance_as_it_is_when_registering_without_compose() {
    let machine = Machine::with_test_slots();
    let neighbour = Project::from_scenario_on(&machine, "template");
    neighbour.initialize_git_and_commit(".env\n");
    ensure(&neighbour);
    let entry = machine.read_registry();
    let env = neighbour.read(".env");
    machine.clear_docker_log();
    let without_compose = Project::from_scenario_on(&machine, "template");
    remove_compose_files(&without_compose);
    without_compose.remove(".env");
    without_compose.write("devslot.toml", DECLARES_AN_APP);
    without_compose.initialize_git_and_commit(".env\n");

    ensure(&without_compose);

    assert_eq!(machine.instance_names().len(), 2);
    assert!(machine.read_registry().contains(entry.trim_end()));
    assert_eq!(neighbour.read(".env"), env);
    assert_eq!(machine.docker_log(), Vec::<String>::new());
}

#[test]
fn should_exit_5_and_start_no_app_when_the_web_port_is_taken_without_compose() {
    let project = project_with(DECLARES_AN_APP);
    project.machine().write_global_config(BUSY_PORT_SLOTS);
    ensure(&project);
    let port: u16 = project
        .read(".env")
        .lines()
        .find_map(|line| line.strip_prefix("DOCS_PORT="))
        .unwrap()
        .parse()
        .unwrap();
    let _listener = TcpListener::bind(("127.0.0.1", port)).unwrap();

    let run = project.run(&["up", "--no-wait"]);

    assert_eq!(run.status, 5, "{}", run.stderr);
    assert!(run.stderr.contains("DOCS_PORT"));
    assert_eq!(project.machine().systemd_units(), Vec::new());
}
