#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The commands of phase 3 end to end: the `.env` block, `ds ensure`, `ds up`,
//! `ds down`, `ds reset`, `ds rm`, `ds prune` and the services state of
//! `ds info`. The real binary runs against the fake docker, in git-initialised
//! temp projects and a pretend machine with its own config, registry and state.

mod support;

use std::collections::BTreeMap;
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use devslot::ensure_cache::{CacheEntry, Fingerprint, entry_path, write_entry};
use serde_json::Value;
use support::{FAKE_ENV, Machine, Project, TEST_SLOTS};

const BLOCK_START: &str = "# >>> devslot";
const BLOCK_END: &str = "# <<< devslot";
const UP_ARGUMENTS: &str = "up -d --wait --wait-timeout 120";
const PROJECT_LABEL: &str = "label=com.docker.compose.project";

fn json_of(run: &support::Run) -> Value {
    serde_json::from_str(&run.stdout).unwrap()
}

fn environment_of(project: &Project) -> BTreeMap<String, String> {
    let run = project.run(&["env", "--format", "json"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    serde_json::from_str(&run.stdout).unwrap()
}

fn name_of(project: &Project) -> String {
    let run = project.run(&["info", "--json"]);
    json_of(&run)["name"].as_str().unwrap().to_owned()
}

fn outside_block(text: &str) -> String {
    let mut is_inside = false;
    let mut kept = String::new();
    for line in text.split_inclusive('\n') {
        if line.starts_with(BLOCK_START) {
            is_inside = true;
        }
        if !is_inside {
            kept.push_str(line);
        }
        if line.starts_with(BLOCK_END) {
            is_inside = false;
        }
    }
    kept
}

fn git_project() -> Project {
    let project = Project::from_scenario("template");
    project.initialize_git(".env\n");
    project
}

fn canonical(project: &Project) -> PathBuf {
    project.path().canonicalize().unwrap()
}

fn dev_compose_of(project: &Project) -> String {
    canonical(project)
        .join("dev.compose.yml")
        .display()
        .to_string()
}

fn instance_count(project: &Project) -> usize {
    project
        .machine()
        .read_registry()
        .matches("[[instance]]")
        .count()
}

fn fixtures_with_container_name() -> tempfile::TempDir {
    let fixtures = tempfile::tempdir().unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/template/docker");
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let text = std::fs::read_to_string(entry.path()).unwrap().replace(
            "\"restart\": \"always\"",
            "\"restart\": \"always\", \"container_name\": \"fixed\"",
        );
        std::fs::write(fixtures.path().join(entry.file_name()), text).unwrap();
    }
    fixtures
}

fn log_has_line_ending_with(project: &Project, suffix: &str) -> bool {
    project
        .machine()
        .docker_log()
        .iter()
        .any(|line| line.ends_with(suffix))
}

#[test]
fn should_write_the_block_and_keep_every_byte_outside_it_when_running() {
    let project = git_project();

    let run = project.run(&["run", "--", "true"]);

    let text = project.read(".env");
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(text.contains(&format!("{BLOCK_START}: generated automatically")));
    assert!(text.contains("COMPOSE_PROJECT_NAME="));
    assert_eq!(outside_block(&text), FAKE_ENV);
    assert!(run.stderr.contains(&format!(
        "ds: wrote the devslot block in {}/.env",
        canonical(&project).display()
    )));
}

#[test]
fn should_not_rewrite_the_env_when_running_a_second_time() {
    let project = git_project();
    project.run(&["run", "--", "true"]);
    let content = project.read(".env");
    let modified = project.modified(".env");

    let second = project.run(&["run", "--", "true"]);

    assert_eq!(project.read(".env"), content);
    assert_eq!(project.modified(".env"), modified);
    assert!(!second.stderr.contains("wrote the devslot block"));
}

#[test]
fn should_create_the_env_of_a_worktree_from_the_main_checkout_without_its_block() {
    let main = Project::from_scenario("template");
    main.initialize_git_and_commit(".env\n");
    main.run(&["run", "--", "true"]);
    let worktree = main.add_worktree("feature");
    assert!(!worktree.exists(".env"));

    let run = worktree.run(&["run", "--", "true"]);

    let text = worktree.read(".env");
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stderr.contains("ds: created "));
    assert!(
        run.stderr
            .contains(&format!("{}/.env", canonical(&main).display()))
    );
    assert_eq!(outside_block(&text), FAKE_ENV);
    assert_eq!(text.matches(BLOCK_START).count(), 1);
    assert!(!text.contains(&format!("COMPOSE_PROJECT_NAME={}\n", name_of(&main))));
    assert!(environment_of(&worktree).contains_key("PORT"));
}

#[test]
fn should_copy_a_main_env_that_is_a_symlink_into_a_new_worktree_without_its_block() {
    let main = Project::from_scenario("template");
    main.initialize_git_and_commit(".env\n");
    main.run(&["run", "--", "true"]);
    let managed = main
        .machine()
        .write_scratch("managed.env", &main.read(".env"));
    main.remove(".env");
    std::os::unix::fs::symlink(&managed, main.path().join(".env")).unwrap();
    let worktree = main.add_worktree("feature");

    let run = worktree.run(&["run", "--", "true"]);

    let text = worktree.read(".env");
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(outside_block(&text), FAKE_ENV);
    assert_eq!(text.matches(BLOCK_START).count(), 1);
    assert!(
        !worktree
            .path()
            .join(".env")
            .symlink_metadata()
            .unwrap()
            .is_symlink()
    );
}

#[test]
fn should_agree_in_doctor_run_and_ensure_that_a_symlinked_example_is_no_source() {
    let project = git_project();
    project.run(&["ensure"]);
    project.remove(".env");
    let outside = project.machine().write_scratch("secret.env", "PORT=3333\n");
    std::os::unix::fs::symlink(&outside, project.path().join(".env.example")).unwrap();

    let doctor = project.run(&["doctor", "--json"]);
    let first = project.run(&["ensure"]);
    let second = project.run(&["ensure"]);

    assert_eq!(doctor.status, 1, "{}", doctor.stdout);
    assert!(doctor.stdout.contains("env_missing"));
    assert_eq!(first.status, 1, "{}", first.stderr);
    assert!(first.stderr.contains("there is no .env"));
    assert_eq!((second.status, second.stderr.as_str()), (0, ""));
    assert!(!project.exists(".env"));
}

#[test]
fn should_refuse_to_run_and_leave_the_env_untouched_when_git_does_not_ignore_it() {
    let project = Project::from_scenario("template");
    project.initialize_git("node_modules\n");

    let run = project.run(&["run", "--", "true"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("git does not ignore .env"));
    assert_eq!(project.read(".env"), FAKE_ENV);
}

#[test]
fn should_refuse_to_ensure_and_leave_the_env_untouched_when_git_does_not_ignore_it() {
    let project = Project::from_scenario("template");
    project.initialize_git("node_modules\n");

    let run = project.run(&["ensure"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("git does not ignore .env"));
    assert_eq!(project.read(".env"), FAKE_ENV);
    assert!(!project.machine().registry_path().exists());
}

#[test]
fn should_register_and_write_the_block_on_the_first_ensure() {
    let project = git_project();

    let run = project.run(&["ensure"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(instance_count(&project), 1);
    assert!(project.read(".env").contains("COMPOSE_PROJECT_NAME="));
    assert!(run.stderr.contains("ds: registered "));
}

#[test]
fn should_make_no_docker_call_on_the_second_ensure() {
    let project = git_project();
    project.run(&["ensure"]);
    project.machine().clear_docker_log();

    let second = project.run_with(&["ensure"], &[("DEVSLOT_DOCKER", "/does/not/exist")]);

    assert_eq!(second.status, 0, "{}", second.stderr);
    assert_eq!(second.stderr, "");
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

const NEW_EXTRA_PORT_CONFIG: &str = "[ports]\nextra = [\"WEB_PORT\"]\n[env]\nAPP_BASE_URL = \"http://${DEVSLOT_HOST}:${WEB_PORT}\"\n";

fn registered_project_with_new_extra_port() -> Project {
    let project = git_project();
    project.run(&["ensure"]);
    project.write("devslot.local.toml", NEW_EXTRA_PORT_CONFIG);
    project.machine().clear_docker_log();
    project
}

#[test]
fn should_allocate_the_new_port_and_write_the_block_when_ensure_runs_after_a_new_extra_port() {
    let project = git_project();
    project.run(&["ensure"]);
    let ports_before = environment_of(&project);
    project.write("devslot.local.toml", NEW_EXTRA_PORT_CONFIG);

    let run = project.run(&["ensure"]);

    let environment = environment_of(&project);
    let text = project.read(".env");
    let web_port = &environment["WEB_PORT"];
    assert_eq!(run.status, 0, "{}", run.stderr);
    let slot_first_port = 14000 + 10 * environment["DEVSLOT_SLOT"].parse::<u16>().unwrap();
    assert!((slot_first_port..slot_first_port + 10).contains(&web_port.parse::<u16>().unwrap()));
    assert!(text.contains(&format!("WEB_PORT={web_port}")));
    assert!(text.contains(&format!(
        "APP_BASE_URL=http://{}:{web_port}",
        environment["DEVSLOT_HOST"]
    )));
    for (name, value) in ports_before
        .iter()
        .filter(|(name, _)| name.ends_with("PORT"))
    {
        assert_eq!(&environment[name], value);
    }
}

#[test]
fn should_recreate_the_env_with_the_new_port_when_it_was_deleted_and_an_extra_port_was_added() {
    let project = git_project();
    project.run(&["ensure"]);
    project.remove(".env");
    project.write(".env.example", FAKE_ENV);
    project.write("devslot.local.toml", NEW_EXTRA_PORT_CONFIG);

    let run = project.run(&["ensure"]);

    let web_port = environment_of(&project)["WEB_PORT"].clone();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(
        project
            .read(".env")
            .contains(&format!("WEB_PORT={web_port}"))
    );
}

#[test]
fn should_make_no_docker_call_on_the_ensure_after_the_one_that_allocated_the_new_port() {
    let project = registered_project_with_new_extra_port();
    project.run(&["ensure"]);
    project.machine().clear_docker_log();

    let second = project.run_with(&["ensure"], &[("DEVSLOT_DOCKER", "/does/not/exist")]);

    assert_eq!(second.status, 0, "{}", second.stderr);
    assert_eq!(second.stderr, "");
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_keep_the_neighbour_slot_and_ports_when_ensure_allocates_a_new_extra_port() {
    let machine = Machine::with_test_slots();
    let project = Project::from_scenario_on(&machine, "template");
    let neighbour = Project::from_scenario_on(&machine, "template");
    project.initialize_git(".env\n");
    neighbour.initialize_git(".env\n");
    project.run(&["ensure"]);
    neighbour.run(&["ensure"]);
    let before = machine.read_registry();
    project.write("devslot.local.toml", NEW_EXTRA_PORT_CONFIG);

    let run = project.run(&["ensure"]);

    let after = machine.read_registry();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        entry_of(&after, &canonical(&neighbour)),
        entry_of(&before, &canonical(&neighbour))
    );
}

#[test]
fn should_refuse_with_exit_1_and_leave_the_env_alone_when_a_reference_stays_unknown_after_the_refresh()
 {
    let project = git_project();
    project.run(&["ensure"]);
    let env_before = project.read(".env");
    project.write("devslot.local.toml", "[env]\nURL = \"http://x:${NOPE}\"\n");

    let run = project.run(&["ensure"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("URL"), "{}", run.stderr);
    assert_eq!(project.read(".env"), env_before);
}

#[test]
fn should_stay_silent_on_the_repeated_ensure_when_a_reference_stays_unknown_with_no_file_change() {
    let project = git_project();
    project.run(&["ensure"]);
    project.write("devslot.local.toml", "[env]\nURL = \"http://x:${NOPE}\"\n");
    project.run(&["ensure"]);
    project.machine().clear_docker_log();

    let second = project.run_with(&["ensure"], &[("DEVSLOT_DOCKER", "/does/not/exist")]);

    assert_eq!(second.status, 0, "{}", second.stderr);
    assert_eq!(second.stderr, "");
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_do_nothing_when_ensure_runs_outside_git() {
    let project = Project::from_scenario("template");

    let run = project.run(&["ensure"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(project.read(".env"), FAKE_ENV);
    assert!(!project.machine().registry_path().exists());
}

#[test]
fn should_do_nothing_when_ensure_runs_outside_the_auto_scope() {
    let project = git_project();
    project.machine().write_global_config(&format!(
        "{TEST_SLOTS}\n[auto]\nexclude = [\"{}\"]\n",
        canonical(&project).display()
    ));

    let run = project.run_with(&["ensure"], &[("DEVSLOT_DOCKER", "/does/not/exist")]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(project.read(".env"), FAKE_ENV);
    assert!(!project.machine().registry_path().exists());
}

#[test]
fn should_do_nothing_when_ensure_runs_without_a_compose_file() {
    let project = git_project();
    project.remove("dev.compose.yml");
    project.remove("compose.yml");

    let run = project.run(&["ensure"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(project.read(".env"), FAKE_ENV);
    assert!(!project.machine().registry_path().exists());
}

#[test]
fn should_write_the_block_again_when_it_was_deleted_by_hand() {
    let project = git_project();
    project.run(&["ensure"]);
    project.write(".env", FAKE_ENV);

    let run = project.run(&["ensure"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(project.read(".env").contains("COMPOSE_PROJECT_NAME="));
    assert!(run.stderr.contains("ds: wrote the devslot block in "));
    assert_eq!(instance_count(&project), 1);
}

#[test]
fn should_report_a_refusal_once_then_stay_quiet_until_the_compose_file_changes() {
    let project = git_project();
    let fixtures = fixtures_with_container_name();
    let environment = [("DOCKER_FAKE_FIXTURES", fixtures.path().to_str().unwrap())];

    let first = project.run_with(&["ensure"], &environment);
    let second = project.run_with(&["ensure"], &environment);
    project.write(
        "dev.compose.yml",
        &format!("{}\n# changed\n", project.read("dev.compose.yml")),
    );
    let third = project.run_with(&["ensure"], &environment);

    assert_eq!(first.status, 1, "{}", first.stderr);
    assert!(first.stderr.contains("service sets container_name"));
    assert_eq!((second.status, second.stderr.as_str()), (0, ""));
    assert_eq!(third.status, 1, "{}", third.stderr);
    assert!(!project.machine().registry_path().exists());
}

#[test]
fn should_report_the_refusal_of_a_registered_checkout_once_until_it_changes() {
    let project = git_project();
    project.run(&["ensure"]);
    project.write(".gitignore", "node_modules\n");
    project.write(".env", FAKE_ENV);

    let first = project.run(&["ensure"]);
    let second = project.run(&["ensure"]);
    project.write(".gitignore", "node_modules\n# changed\n");
    let third = project.run(&["ensure"]);
    project.write(".gitignore", ".env\n");
    let fixed = project.run(&["ensure"]);

    assert_eq!(first.status, 1, "{}", first.stderr);
    assert!(first.stderr.contains("git does not ignore .env"));
    assert_eq!((second.status, second.stderr.as_str()), (0, ""));
    assert_eq!(third.status, 1, "{}", third.stderr);
    assert_eq!(fixed.status, 0, "{}", fixed.stderr);
    assert!(project.read(".env").contains("COMPOSE_PROJECT_NAME="));
}

#[test]
fn should_not_create_the_env_from_an_example_that_is_a_symlink_to_a_file_outside() {
    let project = git_project();
    project.remove(".env");
    let outside = project
        .machine()
        .write_scratch("secret.env", "SECRET=FAKE\nPORT=3333\n");
    std::os::unix::fs::symlink(&outside, project.path().join(".env.example")).unwrap();

    let run = project.run(&["run", "--", "true"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("there is no .env"));
    assert!(!project.exists(".env"));
}

#[test]
fn should_stay_quiet_for_ten_minutes_after_a_docker_failure_unless_the_checkout_changes() {
    let project = git_project();
    let unavailable = [("DEVSLOT_DOCKER", "/does/not/exist")];

    let first = project.run_with(&["ensure"], &unavailable);
    let second = project.run_with(&["ensure"], &unavailable);
    project.write(".gitignore", ".env\n# changed\n");
    let third = project.run_with(&["ensure"], &unavailable);

    assert_eq!(first.status, 2, "{}", first.stderr);
    assert_eq!((second.status, second.stderr.as_str()), (0, ""));
    assert_eq!(third.status, 2, "{}", third.stderr);
}

#[test]
fn should_register_the_checkout_once_and_write_one_block_when_four_ensures_run_in_parallel() {
    let project = git_project();

    let runs: Vec<support::Run> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| project.run(&["ensure"])))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect()
    });

    let text = project.read(".env");
    assert!(
        runs.iter().all(|run| run.status == 0),
        "{runs:?}",
        runs = runs
            .iter()
            .map(|run| run.stderr.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(instance_count(&project), 1);
    assert_eq!(text.matches(BLOCK_START).count(), 1);
    assert_eq!(outside_block(&text), FAKE_ENV);
    assert_eq!(
        runs.iter()
            .filter(|run| run.stderr.contains("ds: registered "))
            .count(),
        1
    );
}

#[test]
fn should_start_the_services_with_the_instance_environment_and_without_the_inherited_compose_file()
{
    let project = git_project();

    let run = project.run_with(
        &["up"],
        &[
            ("COMPOSE_FILE", "/elsewhere.yml"),
            ("DOCKER_FAKE_LOG_ENV", "COMPOSE_FILE"),
        ],
    );

    let name = name_of(&project);
    let dev_compose = dev_compose_of(&project);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "");
    assert!(
        run.stderr
            .contains(&format!("ds: the services of {name} are up"))
    );
    assert!(project.machine().docker_log().contains(&format!(
        "COMPOSE_PROJECT_NAME={name} COMPOSE_FILE={dev_compose} compose -p {name} -f {dev_compose} {UP_ARGUMENTS}"
    )));
}

fn app_unit_of(project: &Project) -> String {
    format!("devslot-app-{}.service", name_of(project))
}

#[test]
fn should_start_the_run_key_as_a_unit_in_the_background_after_the_services() {
    let project = git_project();
    project.write("devslot.toml", "run = \"echo up-$PORT\"\n");

    let run = project.run(&["up"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "");
    assert!(
        run.stderr
            .contains("ds: running echo up-$PORT (from devslot.toml) in the background")
    );
    assert!(log_has_line_ending_with(&project, UP_ARGUMENTS));
    assert_eq!(
        project.machine().systemd_units(),
        vec![(app_unit_of(&project), "active".to_owned())]
    );
}

#[test]
fn should_give_the_unit_the_checkout_the_slice_and_the_launch_command() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");

    project.run(&["up"]);

    let start = project
        .machine()
        .systemd_calls()
        .into_iter()
        .find(|call| call.contains("--unit="))
        .unwrap();
    assert!(start.contains(&format!("--unit={}", app_unit_of(&project))));
    assert!(start.contains("--slice=devslot.slice"));
    assert!(start.contains("--property=MemoryMax=25%"));
    assert!(start.contains("--property=MemorySwapMax=0"));
    assert!(start.contains("--property=KillMode=control-group"));
    assert!(start.contains("--property=LogRateLimitIntervalSec=0"));
    assert!(start.contains(&format!(
        "--property=WorkingDirectory={}",
        project.path().display()
    )));
    assert!(start.ends_with(&format!("internal launch-app {}", name_of(&project))));
}

#[test]
fn should_give_the_unit_the_registry_locations_the_caller_set() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");

    project.run(&["up"]);

    let start = project
        .machine()
        .systemd_calls()
        .into_iter()
        .find(|call| call.contains("--unit="))
        .unwrap();
    assert!(start.contains("--setenv=XDG_CONFIG_HOME=/"));
    assert!(start.contains("--setenv=XDG_STATE_HOME=/"));
}

#[test]
fn should_apply_the_memory_ceiling_of_the_local_config() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");
    project.write("devslot.local.toml", "[app]\nmemory_max = \"2G\"\n");

    project.run(&["up"]);

    let calls = project.machine().systemd_calls();
    assert!(
        calls
            .iter()
            .any(|call| call.contains("--property=MemoryMax=2G"))
    );
    assert!(
        calls
            .iter()
            .any(|call| call.contains("set-property --runtime devslot.slice MemoryMax=60%"))
    );
}

#[test]
fn should_refuse_the_memory_ceiling_in_the_committed_config() {
    let project = git_project();
    project.write(
        "devslot.toml",
        "run = \"true\"\n[app]\nmemory_max = \"2G\"\n",
    );

    let run = project.run(&["up"]);

    assert_eq!(run.status, 2, "{}", run.stderr);
    assert!(
        run.stderr
            .contains("memory_max is not allowed in devslot.toml")
    );
    assert_eq!(project.machine().systemd_units(), vec![]);
}

#[test]
fn should_say_the_app_already_runs_and_start_nothing_when_up_runs_twice() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");
    project.run(&["up"]);

    let second = project.run(&["up"]);

    assert_eq!(second.status, 0, "{}", second.stderr);
    assert!(second.stderr.contains("is already running"));
    let starts = project
        .machine()
        .systemd_calls()
        .iter()
        .filter(|call| call.contains("--unit="))
        .count();
    assert_eq!(starts, 1);
}

#[test]
fn should_tell_to_restart_when_the_app_runs_with_an_older_configuration() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");
    project.run(&["up"]);
    project.write("devslot.toml", "run = \"sleep 1\"\n");

    let second = project.run(&["up"]);

    assert_eq!(second.status, 0, "{}", second.stderr);
    assert!(second.stderr.contains("older configuration: ds restart"));
}

#[test]
fn should_exit_6_with_the_journal_tail_when_the_app_stops_right_after_it_starts() {
    let project = git_project();
    project.write("devslot.toml", "run = \"false\"\n");
    let journal = project
        .machine()
        .write_scratch("journal.txt", "boom: cannot start\n");

    let run = project.run_with(
        &["up"],
        &[
            ("SYSTEMD_FAKE_START_STATE", "failed"),
            ("SYSTEMD_FAKE_JOURNAL", journal.to_str().unwrap()),
        ],
    );

    assert_eq!(run.status, 6, "{}", run.stderr);
    assert!(run.stderr.contains("boom: cannot start"));
}

#[test]
fn should_exit_7_and_start_nothing_when_no_user_manager_answers() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");

    let run = project.run_with(&["up"], &[("SYSTEMD_FAKE_UNREACHABLE", "1")]);

    assert_eq!(run.status, 7, "{}", run.stderr);
    assert!(run.stderr.contains("nothing was started"));
    assert!(!log_has_line_ending_with(&project, UP_ARGUMENTS));
}

#[test]
fn should_start_the_services_only_when_no_user_manager_answers_and_up_has_no_run() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");

    let run = project.run_with(&["up", "--no-run"], &[("SYSTEMD_FAKE_UNREACHABLE", "1")]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(log_has_line_ending_with(&project, UP_ARGUMENTS));
}

#[test]
fn should_stop_the_app_and_start_it_again_and_leave_a_neighbour_alone_when_resetting() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");
    project.run(&["up"]);
    project
        .machine()
        .put_unit("devslot-app-other-9c1d.service", "active");

    let run = project.run(&["reset"]);

    let unit = app_unit_of(&project);
    let calls = project.machine().systemd_calls();
    let stops: Vec<&String> = calls
        .iter()
        .filter(|call| call.contains(" stop "))
        .collect();
    let starts = calls.iter().filter(|call| call.contains("--unit=")).count();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(stops, [&format!("--user stop {unit}")]);
    assert_eq!(starts, 2);
    assert_eq!(
        project.machine().systemd_units(),
        vec![
            (
                "devslot-app-other-9c1d.service".to_owned(),
                "active".to_owned()
            ),
            (unit, "active".to_owned())
        ]
    );
}

#[test]
fn should_exit_6_without_starting_the_app_when_another_program_took_its_web_port() {
    let project = git_project();
    project
        .machine()
        .write_global_config("[slots]\nfirst_port = 17000\nlast_port = 17999\nsize = 10\n");
    project.write("devslot.toml", "run = \"true\"\n[web]\nport = \"PORT\"\n");
    project.run(&["up", "--no-wait"]);
    let port: u16 = environment_of(&project)["PORT"].parse().unwrap();
    let _listener = TcpListener::bind(("127.0.0.1", port)).unwrap();

    let run = project.run(&["reset"]);

    let calls = project.machine().systemd_calls();
    let starts = calls.iter().filter(|call| call.contains("--unit=")).count();
    assert_eq!(run.status, 6, "{}", run.stderr);
    assert!(run.stderr.contains(&format!(
        "ds: error: port {port} (PORT) is used by another program"
    )));
    assert_eq!(starts, 1);
}

#[test]
fn should_leave_the_app_running_and_say_so_when_resetting_one_service() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");
    project.run(&["up"]);

    let run = project.run(&["reset", "postgres"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stderr.contains("the app still runs; ds restart"));
    assert!(
        !project
            .machine()
            .systemd_calls()
            .iter()
            .any(|call| call.contains(" stop "))
    );
}

#[test]
fn should_stop_the_unit_when_down_runs_and_leave_the_unit_of_another_instance() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");
    project.run(&["up"]);
    project
        .machine()
        .put_unit("devslot-app-other-9c1d.service", "active");

    let run = project.run(&["down"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        project.machine().systemd_units(),
        vec![(
            "devslot-app-other-9c1d.service".to_owned(),
            "active".to_owned()
        )]
    );
}

#[test]
fn should_leave_no_failed_unit_after_down() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");
    project.run(&["up"]);
    project.machine().put_unit(&app_unit_of(&project), "failed");

    let run = project.run(&["down"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(project.machine().systemd_units(), vec![]);
}

#[test]
fn should_exit_1_when_down_cannot_stop_the_unit_but_still_stop_the_services() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");
    project.run(&["up"]);

    let run = project.run_with(&["down"], &[("SYSTEMD_FAKE_STOP_FAILS", "1")]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("could not be stopped"));
    assert!(log_has_line_ending_with(&project, "down"));
}

fn fingerprint_file_of(project: &Project, name: &str) -> std::path::PathBuf {
    project
        .machine()
        .state_directory()
        .join("app-fingerprints")
        .join(name)
}

#[test]
fn should_stop_the_unit_and_leave_the_services_when_down_is_app_only() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");
    project.run(&["up"]);
    let name = name_of(&project);
    assert!(fingerprint_file_of(&project, &name).exists());
    let calls_before = project.machine().docker_log().len();

    let run = project.run(&["down", "--app-only"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(project.machine().systemd_units(), vec![]);
    assert_eq!(project.machine().docker_log().len(), calls_before);
    assert!(!fingerprint_file_of(&project, &name).exists());
}

#[test]
fn should_leave_the_app_of_a_neighbour_running_when_down_is_app_only() {
    let (project, name) = registered_project_running_an_app();
    let worktree = project.add_worktree("other");
    worktree.run(&["up"]);
    project.run(&["up"]);

    let run = project.run_in(
        Path::new(ROOT_DIRECTORY),
        &["down", "--app-only", "--instance", &name],
    );

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        project.machine().systemd_units(),
        vec![(
            format!("devslot-app-{}.service", name_of(&worktree)),
            "active".to_owned()
        )]
    );
}

#[test]
fn should_exit_0_and_stop_nothing_when_down_is_app_only_without_a_run_key() {
    let project = git_project();
    project.run(&["ensure"]);
    project
        .machine()
        .put_unit("devslot-app-other-9c1d.service", "active");

    let run = project.run(&["down", "--app-only"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stderr.contains("no app to stop"));
    assert_eq!(project.machine().systemd_units().len(), 1);
}

#[test]
fn should_exit_1_when_the_unit_survives_down_app_only() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");
    project.run(&["up"]);

    let run = project.run_with(&["down", "--app-only"], &[("SYSTEMD_FAKE_STOP_FAILS", "1")]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("could not be stopped"));
}

#[test]
fn should_exit_1_when_the_manager_is_unreachable_for_down_app_only() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");
    project.run(&["up"]);

    let run = project.run_with(
        &["down", "--app-only"],
        &[("SYSTEMD_FAKE_UNREACHABLE", "1")],
    );

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("app was not stopped"));
}

#[test]
fn should_exit_1_when_restart_has_no_run_key() {
    let project = git_project();
    project.run(&["ensure"]);

    let run = project.run(&["restart"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("nothing to restart"));
}

#[test]
fn should_stop_the_unit_then_start_it_again_when_restart_runs() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");
    project.run(&["up"]);
    project.write("devslot.toml", "run = \"sleep 1\"\n");

    let run = project.run(&["restart"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(
        run.stderr
            .contains("running sleep 1 (from devslot.toml) in the background")
    );
    let calls = project.machine().systemd_calls();
    let stop = calls
        .iter()
        .position(|call| call.starts_with("--user stop "))
        .unwrap();
    let start = calls
        .iter()
        .rposition(|call| call.contains("--unit="))
        .unwrap();
    assert!(stop < start);
}

#[test]
fn should_exit_7_when_restart_finds_no_user_manager() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");

    let run = project.run_with(&["restart"], &[("SYSTEMD_FAKE_UNREACHABLE", "1")]);

    assert_eq!(run.status, 7, "{}", run.stderr);
}

#[test]
fn should_print_what_the_journal_holds_when_logs_runs() {
    let project = git_project();
    project.write("devslot.toml", "run = \"true\"\n");
    project.run(&["up"]);
    let journal = project
        .machine()
        .write_scratch("journal.txt", "line one\nline two\n");

    let run = project.run_with(
        &["logs", "-n", "5"],
        &[("SYSTEMD_FAKE_JOURNAL", journal.to_str().unwrap())],
    );

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "line one\nline two\n");
    let call = project
        .machine()
        .systemd_calls()
        .into_iter()
        .last()
        .unwrap();
    assert!(call.contains(&format!(
        "-u {} -o cat --no-pager -n 5",
        app_unit_of(&project)
    )));
}

#[test]
fn should_exit_1_when_logs_runs_in_an_unregistered_checkout() {
    let project = git_project();

    let run = project.run(&["logs"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("not registered"));
}

#[test]
fn should_refuse_to_launch_the_app_by_hand_outside_its_unit() {
    let project = git_project();
    project.write("devslot.toml", "run = \"touch ran-the-app\"\n");
    project.run(&["up"]);

    let run = project.run(&["internal", "launch-app", &name_of(&project)]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("run by systemd"));
    assert!(!project.exists("ran-the-app"));
}

#[test]
fn should_start_the_services_without_running_the_run_key_when_up_has_no_run() {
    let project = git_project();
    project.write("devslot.toml", "run = \"touch ran-the-app\"\n");

    let run = project.run(&["up", "--no-run"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(
        run.stderr
            .contains(&format!("ds: the services of {} are up", name_of(&project)))
    );
    assert!(log_has_line_ending_with(&project, UP_ARGUMENTS));
    assert!(!project.exists("ran-the-app"));
}

#[test]
fn should_refuse_to_start_when_another_program_holds_a_service_port() {
    let project = git_project();
    project
        .machine()
        .write_global_config("[slots]\nfirst_port = 16000\nlast_port = 16999\nsize = 10\n");
    project.run(&["run", "--", "true"]);
    let port: u16 = environment_of(&project)["DB_PORT"].parse().unwrap();
    let _listener = TcpListener::bind(("127.0.0.1", port)).unwrap();

    let run = project.run(&["up"]);

    assert_eq!(run.status, 5, "{}", run.stderr);
    assert!(run.stderr.contains(&format!(
        "ds: error: port {port} (DB_PORT) is used by another program"
    )));
    assert!(
        !project
            .machine()
            .docker_log()
            .iter()
            .any(|line| line.contains(UP_ARGUMENTS))
    );
}

#[test]
fn should_exit_1_when_compose_fails_to_start_the_services() {
    let project = git_project();

    let run = project.run_with(&["up"], &[("DOCKER_FAKE_FAIL_COMMANDS", "up")]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(
        run.stderr
            .contains("did not start or did not become healthy; see the Compose output above")
    );
}

#[test]
fn should_refuse_to_start_when_the_checks_find_an_error() {
    let project = git_project();
    let fixtures = fixtures_with_container_name();

    let run = project.run_with(
        &["up"],
        &[("DOCKER_FAKE_FIXTURES", fixtures.path().to_str().unwrap())],
    );

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("ds up does not start the services"));
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_say_there_is_no_service_to_start_when_the_checkout_has_no_compose_file() {
    let project = git_project();
    project.remove("dev.compose.yml");
    project.remove("compose.yml");

    let run = project.run(&["up"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(
        run.stderr
            .contains("ds: no compose file: no service to start")
    );
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_stop_the_services_of_a_registered_checkout() {
    let project = git_project();
    project.run(&["run", "--", "true"]);

    let run = project.run(&["down"]);

    let name = name_of(&project);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(log_has_line_ending_with(
        &project,
        &format!("compose -p {name} -f {} down", dev_compose_of(&project))
    ));
}

#[test]
fn should_refuse_to_stop_an_unregistered_checkout() {
    let project = git_project();

    let run = project.run(&["down"]);

    assert_eq!(run.status, 1);
    assert!(
        run.stderr
            .contains("ds: error: this checkout is not registered; nothing to stop")
    );
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_delete_the_volumes_then_start_the_services_when_resetting() {
    let project = git_project();
    project.run(&["run", "--", "true"]);
    let name = name_of(&project);
    project.machine().clear_docker_log();

    let run = project.run(&["reset"]);

    let log = project.machine().docker_log();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(
        run.stderr
            .contains(&format!("ds: resetting the data of {name} ("))
    );
    assert_eq!(log.len(), 4, "{log:?}");
    assert!(log[0].ends_with(&format!("ps -aq --filter {PROJECT_LABEL}={name}")));
    assert!(log[1].starts_with("COMPOSE_PROJECT_NAME= volume ls -q"));
    assert!(log[2].starts_with("COMPOSE_PROJECT_NAME= network ls -q"));
    assert!(log[3].ends_with(UP_ARGUMENTS));
    assert!(!log.iter().any(|line| line.contains(" down")));
}

#[test]
fn should_reset_only_the_service_when_one_is_named() {
    let project = git_project();
    project.run(&["run", "--", "true"]);
    let name = name_of(&project);
    let volumes = project
        .machine()
        .write_scratch("volumes", "app_postgres-volume\nother_postgres-volume\n");
    project.machine().clear_docker_log();

    let run = project.run_with(
        &["reset", "postgres"],
        &[("DOCKER_FAKE_VOLUMES", volumes.to_str().unwrap())],
    );

    let log = project.machine().docker_log();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(log.len(), 4, "{log:?}");
    assert!(log[0].ends_with("rm -s -f -v postgres"));
    assert!(log[1].ends_with(&format!(
        "volume ls -q --filter label=com.docker.compose.project={name} --filter label=com.docker.compose.volume=postgres-volume"
    )));
    assert!(log[2].ends_with("volume rm app_postgres-volume other_postgres-volume"));
    assert!(log[3].ends_with(&format!("{UP_ARGUMENTS} postgres")));
}

#[test]
fn should_refuse_to_reset_a_service_the_compose_does_not_have() {
    let project = git_project();
    project.run(&["run", "--", "true"]);

    let run = project.run(&["reset", "mysql"]);

    assert_eq!(run.status, 1);
    assert!(run.stderr.contains("no service named mysql"));
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_refuse_to_reset_an_unregistered_checkout() {
    let project = git_project();

    let run = project.run(&["reset"]);

    assert_eq!(run.status, 1);
    assert!(run.stderr.contains("not registered; nothing to reset"));
}

#[test]
fn should_bring_the_checkout_back_to_its_default_configuration_and_opt_it_out() {
    let project = git_project();
    let before = project.read(".env");
    project.run(&["run", "--", "true"]);
    let name = name_of(&project);
    let machine = project.machine();
    let containers = machine.write_scratch("containers", "c1\nc2\n");
    let volumes = machine.write_scratch("volumes", "v1\n");
    let networks = machine.write_scratch("networks", "n1\n");
    machine.clear_docker_log();

    let run = project.run_with(
        &["rm", "--yes"],
        &[
            ("DOCKER_FAKE_CONTAINERS", containers.to_str().unwrap()),
            ("DOCKER_FAKE_VOLUMES", volumes.to_str().unwrap()),
            ("DOCKER_FAKE_NETWORKS", networks.to_str().unwrap()),
        ],
    );

    let registry = machine.read_registry();
    let path = canonical(&project).display().to_string();
    let log = machine.docker_log();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(log.len(), 6, "{log:?}");
    assert!(log[0].ends_with(&format!("ps -aq --filter {PROJECT_LABEL}={name}")));
    assert!(log[1].ends_with("rm -f -v c1 c2"));
    assert!(log[2].ends_with(&format!("volume ls -q --filter {PROJECT_LABEL}={name}")));
    assert!(log[3].ends_with("volume rm v1"));
    assert!(log[4].ends_with(&format!("network ls -q --filter {PROJECT_LABEL}={name}")));
    assert!(log[5].ends_with("network rm n1"));
    assert!(!log.iter().any(|line| line.contains(" compose ")));
    assert_eq!(project.read(".env"), before);
    assert_eq!(instance_count(&project), 0);
    assert!(registry.contains(&format!("opted_out = [\"{path}\"]")));
    assert!(run.stderr.contains(&format!(
        "ds: {path} is back to its default configuration and opted out of automatic registration"
    )));
}

#[test]
fn should_never_let_the_compose_model_choose_what_rm_reset_and_prune_delete() {
    let (alive, gone) = two_registered_projects();
    let model = alive.machine().write_scratch(
        "model.json",
        r#"{"volumes":{"data":{"name":"victim_pgdata"}}}"#,
    );
    let environment = [("DOCKER_FAKE_MODEL", model.to_str().unwrap())];
    std::fs::remove_dir_all(gone.path()).unwrap();
    alive.machine().clear_docker_log();

    let reset = alive.run_with(&["reset"], &environment);
    let prune = alive.run_with(&["prune", "--yes"], &environment);
    let rm = alive.run_with(&["rm", "--yes"], &environment);

    let log = alive.machine().docker_log();
    assert_eq!(reset.status, 1, "{}", reset.stderr);
    assert_eq!(
        (prune.status, rm.status),
        (0, 0),
        "{}{}",
        prune.stderr,
        rm.stderr
    );
    assert!(!log.iter().any(|line| line.contains(" down")), "{log:?}");
    assert!(!log.iter().any(|line| line.contains("victim_pgdata")));
}

#[test]
fn should_refuse_to_start_when_the_resolved_model_names_a_volume_outside_the_project() {
    let project = git_project();
    let model = project.machine().write_scratch(
        "model.json",
        r#"{"volumes":{"postgres-volume":{"name":"victim_pgdata"}}}"#,
    );

    let run = project.run_with(&["up"], &[("DOCKER_FAKE_MODEL", model.to_str().unwrap())]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(
        run.stderr
            .contains("volume postgres-volume is external or has a name")
    );
    assert!(!run.stderr.contains("victim_pgdata"));
    assert!(
        !project
            .machine()
            .docker_log()
            .iter()
            .any(|line| line.contains(UP_ARGUMENTS))
    );
}

#[test]
fn should_leave_an_opted_out_checkout_alone_until_an_explicit_run_registers_it_again() {
    let project = git_project();
    let before = project.read(".env");
    project.run(&["run", "--", "true"]);
    project.run(&["rm", "--yes"]);
    let registry_after_rm = project.machine().read_registry();

    let ensure = project.run(&["ensure"]);
    let explicit = project.run(&["run", "--", "true"]);

    assert_eq!((ensure.status, ensure.stderr.as_str()), (0, ""));
    assert_eq!(explicit.status, 0, "{}", explicit.stderr);
    assert!(registry_after_rm.contains("opted_out"));
    assert!(
        explicit
            .stderr
            .contains("was opted out by ds rm; registering it again")
    );
    assert_eq!(instance_count(&project), 1);
    assert!(!project.machine().read_registry().contains(&format!(
        "opted_out = [\"{}\"]",
        canonical(&project).display()
    )));
    assert_eq!(outside_block(&project.read(".env")), before);
}

#[test]
fn should_do_nothing_on_ensure_while_the_checkout_stays_opted_out() {
    let project = git_project();
    project.run(&["run", "--", "true"]);
    project.run(&["rm", "--yes"]);
    let env = project.read(".env");
    let registry = project.machine().read_registry();

    let run = project.run(&["ensure"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(project.read(".env"), env);
    assert_eq!(project.machine().read_registry(), registry);
}

#[test]
fn should_change_nothing_when_rm_has_no_terminal_and_no_yes() {
    let project = git_project();
    project.run(&["run", "--", "true"]);
    let env = project.read(".env");
    let registry = project.machine().read_registry();
    project.machine().clear_docker_log();

    let run = project.run(&["rm"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(
        run.stderr
            .contains("ds: error: ds rm deletes data; run it in a terminal or pass --yes")
    );
    assert_eq!(project.read(".env"), env);
    assert_eq!(project.machine().read_registry(), registry);
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_only_record_the_opt_out_when_rm_runs_on_an_unregistered_checkout() {
    let project = git_project();

    let run = project.run(&["rm"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(project.machine().read_registry().contains(&format!(
        "opted_out = [\"{}\"]",
        canonical(&project).display()
    )));
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
    assert_eq!(project.read(".env"), FAKE_ENV);
}

#[test]
fn should_remove_a_foreign_block_without_any_docker_call_when_rm_runs_on_an_unregistered_checkout()
{
    let project = git_project();
    project.write(
        ".env",
        &format!(
            "{FAKE_ENV}{BLOCK_START}: generated automatically, do not edit by hand >>>\nCOMPOSE_PROJECT_NAME=someone-elses\n# <<< devslot <<<\n"
        ),
    );

    let run = project.run(&["rm"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(project.read(".env"), FAKE_ENV);
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
    assert!(run.stderr.contains("ds: removed the devslot block from "));
}

#[test]
fn should_keep_the_instance_and_the_block_when_docker_fails_to_delete_the_data() {
    let project = git_project();
    project.run(&["run", "--", "true"]);
    let env = project.read(".env");
    let registry = project.machine().read_registry();

    let containers = project.machine().write_scratch("containers", "c1\n");

    let run = project.run_with(
        &["rm", "--yes"],
        &[
            ("DOCKER_FAKE_CONTAINERS", containers.to_str().unwrap()),
            ("DOCKER_FAKE_FAIL_COMMANDS", "docker_rm"),
        ],
    );

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(
        run.stderr
            .contains("nothing else was changed, run ds rm again")
    );
    assert_eq!(project.read(".env"), env);
    assert_eq!(project.machine().read_registry(), registry);
}

#[test]
fn should_refuse_to_remove_when_the_block_of_the_env_is_malformed_and_delete_nothing() {
    let project = git_project();
    project.run(&["run", "--", "true"]);
    let broken = format!("{}\n{BLOCK_START}: broken\n", project.read(".env"));
    project.write(".env", &broken);
    project.machine().clear_docker_log();

    let run = project.run(&["rm", "--yes"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert_eq!(project.read(".env"), broken);
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
    assert_eq!(instance_count(&project), 1);
}

fn two_registered_projects() -> (Project, Project) {
    let machine = Machine::with_test_slots();
    let alive = Project::from_scenario_on(&machine, "template");
    let gone = Project::from_scenario_on(&machine, "template");
    alive.run(&["run", "--", "true"]);
    gone.run(&["run", "--", "true"]);
    (alive, gone)
}

fn entry_of(registry: &str, path: &Path) -> String {
    registry
        .split("[[instance]]")
        .find(|entry| entry.contains(&format!("path = \"{}\"", path.display())))
        .unwrap()
        .trim()
        .to_owned()
}

#[test]
fn should_forget_only_the_gone_instance_and_leave_the_other_entry_untouched() {
    let (alive, gone) = two_registered_projects();
    let gone_name = name_of(&gone);
    let alive_name = name_of(&alive);
    let gone_path = canonical(&gone);
    let before = alive.machine().read_registry();
    std::fs::remove_dir_all(gone.path()).unwrap();
    alive.machine().clear_docker_log();

    let run = alive.run(&["prune", "--yes"]);

    let after = alive.machine().read_registry();
    let log = alive.machine().docker_log();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(instance_count(&alive), 1);
    assert!(!after.contains(&gone_path.display().to_string()));
    assert_eq!(
        entry_of(&after, &canonical(&alive)),
        entry_of(&before, &canonical(&alive))
    );
    assert_eq!(log.len(), 3, "{log:?}");
    assert!(log[0].ends_with(&format!("ps -aq --filter {PROJECT_LABEL}={gone_name}")));
    assert!(log[1].ends_with(&format!(
        "volume ls -q --filter {PROJECT_LABEL}={gone_name}"
    )));
    assert!(log[2].ends_with(&format!(
        "network ls -q --filter {PROJECT_LABEL}={gone_name}"
    )));
    assert!(
        !log.iter()
            .any(|line| line.contains(&alive_name) || line.contains(" down"))
    );
}

fn write_ensure_entry(machine: &Machine, root: &Path) -> PathBuf {
    let path = entry_path(&machine.state_directory(), root);
    write_entry(&path, &CacheEntry::refusal(Fingerprint::none())).unwrap();
    path
}

#[test]
fn should_delete_the_ensure_entry_of_a_pruned_checkout_and_keep_the_other() {
    let (alive, gone) = two_registered_projects();
    let gone_entry = write_ensure_entry(alive.machine(), &canonical(&gone));
    let alive_entry = write_ensure_entry(alive.machine(), &canonical(&alive));
    std::fs::remove_dir_all(gone.path()).unwrap();

    let run = alive.run(&["prune", "--yes"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(!gone_entry.exists());
    assert!(alive_entry.exists());
}

#[test]
fn should_delete_the_ensure_entry_of_a_removed_checkout_and_keep_the_other() {
    let (alive, removed) = two_registered_projects();
    let removed_entry = write_ensure_entry(alive.machine(), &canonical(&removed));
    let alive_entry = write_ensure_entry(alive.machine(), &canonical(&alive));

    let run = removed.run(&["rm", "--yes"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(!removed_entry.exists());
    assert!(alive_entry.exists());
}

#[test]
fn should_keep_the_entry_and_exit_1_when_the_cleanup_of_a_gone_instance_fails() {
    let (alive, gone) = two_registered_projects();
    std::fs::remove_dir_all(gone.path()).unwrap();
    let before = alive.machine().read_registry();

    let run = alive.run_with(
        &["prune", "--yes"],
        &[("DOCKER_FAKE_FAIL_COMMANDS", "docker_ps")],
    );

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("it stays in the registry"));
    assert_eq!(alive.machine().read_registry(), before);
}

#[test]
fn should_change_nothing_when_prune_has_no_terminal_and_no_yes() {
    let (alive, gone) = two_registered_projects();
    let gone_name = name_of(&gone);
    std::fs::remove_dir_all(gone.path()).unwrap();
    let before = alive.machine().read_registry();
    alive.machine().clear_docker_log();

    let run = alive.run(&["prune"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains(&gone_name));
    assert!(
        run.stderr
            .contains("ds prune deletes data; run it in a terminal or pass --yes")
    );
    assert_eq!(alive.machine().read_registry(), before);
    assert_eq!(alive.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_stop_the_app_of_the_removed_instance_and_leave_the_app_of_the_other_one() {
    let (alive, removed) = two_registered_projects();
    alive.machine().put_unit(&app_unit_of(&alive), "active");
    alive.machine().put_unit(&app_unit_of(&removed), "active");

    let run = removed.run(&["rm", "--yes"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        alive.machine().systemd_units(),
        vec![(app_unit_of(&alive), "active".to_owned())]
    );
}

#[test]
fn should_keep_the_instance_and_exit_1_when_rm_cannot_stop_the_app() {
    let (alive, removed) = two_registered_projects();
    removed.machine().put_unit(&app_unit_of(&removed), "active");
    let before = alive.machine().read_registry();

    let run = removed.run_with(&["rm", "--yes"], &[("SYSTEMD_FAKE_STOP_FAILS", "1")]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("could not be stopped"));
    assert_eq!(alive.machine().read_registry(), before);
}

#[test]
fn should_stop_the_apps_of_gone_instances_and_of_no_instance_when_prune_runs() {
    let (alive, gone) = two_registered_projects();
    alive.machine().put_unit(&app_unit_of(&alive), "active");
    alive.machine().put_unit(&app_unit_of(&gone), "active");
    alive
        .machine()
        .put_unit("devslot-app-nobody-0000.service", "active");
    std::fs::remove_dir_all(gone.path()).unwrap();

    let run = alive.run(&["prune", "--yes"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        alive.machine().systemd_units(),
        vec![(app_unit_of(&alive), "active".to_owned())]
    );
}

#[test]
fn should_keep_the_app_of_no_instance_when_prune_has_no_terminal_and_no_yes() {
    let (alive, _gone) = two_registered_projects();
    alive
        .machine()
        .put_unit("devslot-app-nobody-0000.service", "active");

    alive.run(&["prune"]);

    assert_eq!(
        alive.machine().systemd_units(),
        vec![(
            "devslot-app-nobody-0000.service".to_owned(),
            "active".to_owned()
        )]
    );
}

#[test]
fn should_keep_every_app_when_prune_runs_with_a_registry_that_does_not_exist() {
    let project = git_project();
    project
        .machine()
        .put_unit("devslot-app-elsewhere-0000.service", "active");

    project.run(&["prune", "--yes"]);

    assert_eq!(
        project.machine().systemd_units(),
        vec![(
            "devslot-app-elsewhere-0000.service".to_owned(),
            "active".to_owned()
        )]
    );
}

#[test]
fn should_say_there_is_nothing_to_prune_when_every_folder_exists() {
    let (alive, _gone) = two_registered_projects();

    let run = alive.run(&["prune"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stderr.contains("ds: nothing to prune"));
}

#[test]
fn should_neither_create_nor_modify_the_env_when_writing_is_disabled() {
    let project = git_project();
    project
        .machine()
        .write_global_config(&format!("{TEST_SLOTS}\n[write]\nenabled = false\n"));

    let first = project.run(&["run", "--", "true"]);
    project.remove(".env");
    project.write(".env.example", "PORT=3333\n");
    let second = project.run(&["run", "--", "true"]);

    assert_eq!(first.status, 0, "{}", first.stderr);
    assert_eq!(second.status, 0, "{}", second.stderr);
    assert!(!project.exists(".env"));
}

#[test]
fn should_leave_the_env_bytes_alone_when_writing_is_disabled() {
    let project = git_project();
    project
        .machine()
        .write_global_config(&format!("{TEST_SLOTS}\n[write]\nenabled = false\n"));

    project.run(&["run", "--", "true"]);

    assert_eq!(project.read(".env"), FAKE_ENV);
}

#[test]
fn should_give_the_services_state_and_the_urls_of_the_web_ports_in_info() {
    let project = git_project();
    project.run(&["run", "--", "true"]);
    let ps = project.machine().write_scratch(
        "ps.json",
        r#"[{"Service":"postgres","State":"running","Publishers":[{"PublishedPort":14999}]}]"#,
    );

    let running = project.run_with(
        &["info", "--json"],
        &[("DOCKER_FAKE_PS", ps.to_str().unwrap())],
    );
    let none = project.run(&["info", "--json"]);
    let unknown = project.run_with(&["info", "--json"], &[("DOCKER_FAKE_FAIL_COMMANDS", "ps")]);
    let text = project.run_with(&["info"], &[("DOCKER_FAKE_PS", ps.to_str().unwrap())]);

    let info = json_of(&running);
    let ports = info["ports"].as_array().unwrap();
    let port_of = |name: &str| ports.iter().find(|port| port["var"] == name).unwrap();
    assert_eq!(info["services"], "running");
    assert_eq!(json_of(&none)["services"], "none");
    assert_eq!(json_of(&unknown)["services"], "unknown");
    assert_eq!(
        port_of("PORT")["url"],
        format!("http://localhost:{}", port_of("PORT")["port"])
    );
    assert!(port_of("DB_PORT").get("url").is_none());
    assert!(text.stdout.contains("Services:      running\n"));
    assert!(text.stdout.contains("http://localhost:"));
}

#[test]
fn should_still_show_the_info_when_the_env_section_is_invalid() {
    let project = git_project();
    project.run(&["run", "--", "true"]);
    project.write("devslot.local.toml", "[env]\nURL = \"http://x:${NOPE}\"\n");

    let run = project.run(&["info", "--json"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(json_of(&run)["registered"], true);
}

#[test]
fn should_say_stopped_when_the_containers_exist_and_none_runs() {
    let project = git_project();
    project.run(&["run", "--", "true"]);
    let ps = project.machine().write_scratch(
        "ps.json",
        r#"[{"Service":"postgres","State":"exited","Publishers":[]}]"#,
    );

    let run = project.run_with(
        &["info", "--json"],
        &[("DOCKER_FAKE_PS", ps.to_str().unwrap())],
    );

    assert_eq!(json_of(&run)["services"], "stopped");
}

#[test]
fn should_say_the_checkout_is_opted_out_in_info_after_rm() {
    let project = git_project();
    project.run(&["run", "--", "true"]);
    project.run(&["rm", "--yes"]);

    let json = project.run(&["info", "--json"]);
    let text = project.run(&["info"]);

    assert_eq!(json_of(&json)["registered"], false);
    assert_eq!(json_of(&json)["opted_out"], true);
    assert!(
        text.stdout
            .contains("opted out by ds rm; ds up or ds run registers it again")
    );
}

#[test]
fn should_not_say_opted_out_in_info_for_a_checkout_that_never_was() {
    let project = git_project();

    let json = project.run(&["info", "--json"]);

    assert_eq!(json_of(&json)["opted_out"], false);
}

#[test]
fn should_document_exit_codes_in_the_help_of_each_new_command() {
    let project = Project::empty();

    for command in ["up", "down", "reset", "rm", "prune", "ensure"] {
        let run = project.run(&[command, "--help"]);

        assert_eq!(run.status, 0, "{command}");
        assert!(run.stdout.contains("Exit codes:"), "{command}");
        assert!(run.stdout.contains("XDG_STATE_HOME"), "{command}");
    }
}

#[test]
fn should_refuse_to_write_the_block_and_stay_silent_on_repeat_when_git_tracks_a_forcing_local_config()
 {
    let project = git_project();
    project.run(&["ensure"]);
    let env_before = project.read(".env");
    project.write("devslot.local.toml", "[env]\nPORT = \"3333\"\n");
    project.git(&["add", "devslot.local.toml"]);

    let first = project.run(&["ensure"]);
    let second = project.run(&["ensure"]);

    assert_eq!(first.status, 1, "{}", first.stderr);
    assert!(
        first.stderr.contains("git tracks this file"),
        "{}",
        first.stderr
    );
    assert_eq!((second.status, second.stderr.as_str()), (0, ""));
    assert_eq!(project.read(".env"), env_before);
}

fn fixtures_with_new_compose_port() -> tempfile::TempDir {
    let fixtures = tempfile::tempdir().unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/template/docker");
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), fixtures.path().join(entry.file_name())).unwrap();
    }
    let variables_file = fixtures.path().join("dev.compose.yml.variables.json");
    let mut variables: Value =
        serde_json::from_str(&std::fs::read_to_string(&variables_file).unwrap()).unwrap();
    variables["NEW_PORT"] = serde_json::json!({
        "Name": "NEW_PORT",
        "DefaultValue": "6000",
        "PresenceValue": "6000",
        "Required": false
    });
    std::fs::write(&variables_file, variables.to_string()).unwrap();
    let config_file = fixtures.path().join("dev.compose.yml.config.json");
    let mut config: Value =
        serde_json::from_str(&std::fs::read_to_string(&config_file).unwrap()).unwrap();
    config["services"]["cache"] = serde_json::json!({
        "image": "redis:8",
        "ports": [{ "mode": "ingress", "target": 6000, "published": "61001", "protocol": "tcp" }]
    });
    std::fs::write(&config_file, config.to_string()).unwrap();
    fixtures
}

fn gain_new_compose_port(project: &Project) -> tempfile::TempDir {
    let compose = project.read("dev.compose.yml");
    project.write("dev.compose.yml", &format!("{compose}# NEW_PORT\n"));
    fixtures_with_new_compose_port()
}

fn with_fixtures(fixtures: &tempfile::TempDir) -> [(&'static str, &str); 1] {
    [("DOCKER_FAKE_FIXTURES", fixtures.path().to_str().unwrap())]
}

fn block_value(project: &Project, name: &str) -> Option<String> {
    project
        .read(".env")
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{name}=")).map(str::to_owned))
}

fn touch(project: &Project, relative: &str) {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(project.path().join(relative))
        .unwrap();
    file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000))
        .unwrap();
}

fn ensure_without_docker(project: &Project, fixtures: &tempfile::TempDir) -> support::Run {
    project.run_with(
        &["ensure"],
        &[
            ("DEVSLOT_DOCKER", "/does/not/exist"),
            ("DOCKER_FAKE_FIXTURES", fixtures.path().to_str().unwrap()),
        ],
    )
}

#[test]
fn should_allocate_the_new_compose_port_inside_the_slot_when_ensure_runs_after_the_compose_gained_it()
 {
    let project = git_project();
    project.run(&["ensure"]);
    let ports_before = environment_of(&project);
    let fixtures = gain_new_compose_port(&project);

    let run = project.run_with(&["ensure"], &with_fixtures(&fixtures));

    let environment = environment_of(&project);
    let new_port: u16 = block_value(&project, "NEW_PORT").unwrap().parse().unwrap();
    let slot_first_port = 14000 + 10 * environment["DEVSLOT_SLOT"].parse::<u16>().unwrap();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!((slot_first_port..slot_first_port + 10).contains(&new_port));
    for (name, value) in ports_before
        .iter()
        .filter(|(name, _)| name.ends_with("PORT"))
    {
        assert_eq!(&environment[name], value);
    }
}

#[test]
fn should_make_no_docker_call_on_the_ensure_after_the_one_that_allocated_the_new_compose_port() {
    let project = git_project();
    project.run(&["ensure"]);
    let fixtures = gain_new_compose_port(&project);
    project.run_with(&["ensure"], &with_fixtures(&fixtures));
    project.machine().clear_docker_log();

    let second = ensure_without_docker(&project, &fixtures);

    assert_eq!(second.status, 0, "{}", second.stderr);
    assert_eq!(second.stderr, "");
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_make_no_docker_call_in_ensure_when_a_run_registered_the_new_compose_port() {
    let project = git_project();
    project.run(&["ensure"]);
    let fixtures = gain_new_compose_port(&project);
    let run = project.run_with(&["run", "--", "true"], &with_fixtures(&fixtures));
    assert_eq!(run.status, 0, "{}", run.stderr);
    project.machine().clear_docker_log();

    let ensure = ensure_without_docker(&project, &fixtures);

    assert_eq!(ensure.status, 0, "{}", ensure.stderr);
    assert_eq!(ensure.stderr, "");
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_leave_the_neighbour_entry_untouched_when_ensure_allocates_a_new_compose_port() {
    let machine = Machine::with_test_slots();
    let project = Project::from_scenario_on(&machine, "template");
    let neighbour = Project::from_scenario_on(&machine, "template");
    project.initialize_git(".env\n");
    neighbour.initialize_git(".env\n");
    project.run(&["ensure"]);
    neighbour.run(&["ensure"]);
    let before = machine.read_registry();
    let fixtures = gain_new_compose_port(&project);

    let run = project.run_with(&["ensure"], &with_fixtures(&fixtures));

    let after = machine.read_registry();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_ne!(
        entry_of(&after, &canonical(&project)),
        entry_of(&before, &canonical(&project))
    );
    assert_eq!(
        entry_of(&after, &canonical(&neighbour)),
        entry_of(&before, &canonical(&neighbour))
    );
}

#[test]
fn should_allocate_port_when_ensure_runs_after_the_env_example_gained_it() {
    let project = git_project();
    project.write(
        ".env",
        "DB_HOST=localhost\nDB_PORT=5432\nDB_USER=root\nDB_PASSWORD=FAKE\nDB_DATABASE=app\n",
    );
    project.run(&["ensure"]);
    assert_eq!(block_value(&project, "PORT"), None);
    project.write(".env.example", "PORT=3000\n");

    let run = project.run(&["ensure"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(block_value(&project, "PORT").is_some());
}

#[test]
fn should_probe_once_then_stay_silent_when_the_discovery_stamp_is_missing() {
    let project = git_project();
    project.run(&["ensure"]);
    let stamp = devslot::ensure_cache::discovery_stamp_path(
        &project.machine().state_directory(),
        &canonical(&project),
    );
    assert!(stamp.exists());
    std::fs::remove_file(&stamp).unwrap();

    let first = project.run(&["ensure"]);
    project.machine().clear_docker_log();
    let second = project.run_with(&["ensure"], &[("DEVSLOT_DOCKER", "/does/not/exist")]);

    assert_eq!(first.status, 0, "{}", first.stderr);
    assert!(stamp.exists());
    assert_eq!(second.status, 0, "{}", second.stderr);
    assert_eq!(second.stderr, "");
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_fill_the_origin_of_an_old_entry_when_ensure_runs_with_a_matching_discovery_stamp() {
    let project = git_project();
    project.run(&["ensure"]);
    project.machine().strip_origin_from_registry();

    let run = project.run(&["ensure"]);

    let registry = project.machine().read_registry();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stderr, "");
    assert_eq!(registry.matches("project = ").count(), 1, "{registry}");
    assert!(registry.contains("worktree = false\n"), "{registry}");
}

#[test]
fn should_stay_silent_when_the_refresh_changes_nothing_on_a_project_with_a_standing_warning() {
    let project = git_project();
    project.write(".env.example", "DEVSLOT_HOST=example.test\n");
    let first = project.run(&["ensure"]);
    assert!(first.stderr.contains("report warnings"), "{}", first.stderr);
    touch(&project, "dev.compose.yml");

    let second = project.run(&["ensure"]);

    assert_eq!(second.status, 0, "{}", second.stderr);
    assert_eq!(second.stderr, "");
}

#[test]
fn should_rewrite_the_block_and_report_the_refusal_once_when_the_refresh_is_refused() {
    let project = git_project();
    project.run(&["ensure"]);
    let fixtures = fixtures_with_container_name();
    let compose = project.read("dev.compose.yml");
    project.write("dev.compose.yml", &format!("{compose}# container_name\n"));
    project.write(".env", FAKE_ENV);

    let first = project.run_with(&["ensure"], &with_fixtures(&fixtures));
    let second = project.run_with(&["ensure"], &with_fixtures(&fixtures));

    assert_eq!(first.status, 1, "{}", first.stderr);
    assert!(first.stderr.contains("container_name"));
    assert!(
        first
            .stderr
            .contains("did not refresh the registration of this checkout")
    );
    assert!(!first.stderr.contains("did not register this checkout"));
    assert!(project.read(".env").contains("COMPOSE_PROJECT_NAME="));
    assert_eq!(second.status, 0, "{}", second.stderr);
    assert_eq!(second.stderr, "");
}

const ROOT_DIRECTORY: &str = "/";

fn registered_project_running_an_app() -> (Project, String) {
    let project = Project::from_scenario("template");
    project.write("devslot.toml", "run = \"true\"\n");
    project.initialize_git_and_commit(".env\n");
    project.run(&["up", "--no-run"]);
    let name = name_of(&project);
    (project, name)
}

#[test]
fn should_start_the_app_of_a_named_instance_from_another_folder() {
    let (project, name) = registered_project_running_an_app();

    let run = project.run_in(Path::new(ROOT_DIRECTORY), &["up", "--instance", &name]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        project.machine().systemd_units(),
        vec![(format!("devslot-app-{name}.service"), "active".to_owned())]
    );
}

#[test]
fn should_stop_the_app_of_a_named_instance_from_another_folder() {
    let (project, name) = registered_project_running_an_app();
    project.run(&["up"]);

    let run = project.run_in(Path::new(ROOT_DIRECTORY), &["down", "--instance", &name]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(project.machine().systemd_units(), vec![]);
}

#[test]
fn should_start_the_app_again_of_a_named_instance_from_another_folder() {
    let (project, name) = registered_project_running_an_app();
    project.run(&["up"]);
    let calls_before = project.machine().systemd_calls().len();

    let run = project.run_in(Path::new(ROOT_DIRECTORY), &["restart", "--instance", &name]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(project.machine().systemd_calls().len() > calls_before);
    assert_eq!(
        project.machine().systemd_units(),
        vec![(format!("devslot-app-{name}.service"), "active".to_owned())]
    );
}

#[test]
fn should_print_the_journal_of_a_named_instance_from_another_folder() {
    let (project, name) = registered_project_running_an_app();
    let journal = project.machine().write_scratch("journal.txt", "hello\n");

    let run = project.run_in_with(
        Path::new(ROOT_DIRECTORY),
        &["logs", "--instance", &name],
        &[("SYSTEMD_FAKE_JOURNAL", journal.to_str().unwrap())],
    );

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "hello\n");
}

#[test]
fn should_exit_4_when_the_named_instance_is_unknown() {
    let (project, _) = registered_project_running_an_app();

    for verb in ["up", "down", "restart", "logs"] {
        let run = project.run_in(Path::new(ROOT_DIRECTORY), &[verb, "--instance", "nobody"]);

        assert_eq!(run.status, 4, "{verb}: {}", run.stderr);
        assert!(run.stderr.contains("no instance is named nobody"), "{verb}");
    }
    assert_eq!(project.machine().systemd_units(), vec![]);
}

#[test]
fn should_exit_2_before_anything_runs_when_the_instance_name_is_invalid() {
    let (project, _) = registered_project_running_an_app();
    let too_long = "a".repeat(256);

    for name in ["Bad Name", "../x", "a.b", "", too_long.as_str()] {
        for verb in ["up", "down", "restart", "logs"] {
            let run = project.run_in(Path::new(ROOT_DIRECTORY), &[verb, "--instance", name]);

            assert_eq!(run.status, 2, "{verb} {name:?}: {}", run.stderr);
        }
    }
    assert_eq!(project.machine().systemd_units(), vec![]);
}

#[test]
fn should_exit_1_and_point_to_the_removal_when_the_folder_of_the_named_instance_is_gone() {
    let (project, name) = registered_project_running_an_app();
    let worktree = project.add_worktree("gone");
    worktree.run(&["up", "--no-run"]);
    let worktree_name = name_of(&worktree);
    let path = worktree.path().to_path_buf();
    std::fs::remove_dir_all(&path).unwrap();

    for verb in ["up", "down", "restart"] {
        let run = project.run_in(
            Path::new(ROOT_DIRECTORY),
            &[verb, "--instance", &worktree_name],
        );

        assert_eq!(run.status, 1, "{verb}: {}", run.stderr);
        let command = format!("worktree rm --instance {worktree_name}");
        assert!(run.stderr.contains(&command), "{verb}: {}", run.stderr);
    }
    assert!(project.machine().instance_names().contains(&name));
}

#[test]
fn should_exit_5_when_a_port_of_the_named_instance_is_used_by_another_program() {
    let project = git_project();
    project
        .machine()
        .write_global_config("[slots]\nfirst_port = 16000\nlast_port = 16999\nsize = 10\n");
    project.run(&["run", "--", "true"]);
    let name = name_of(&project);
    let port: u16 = environment_of(&project)["DB_PORT"].parse().unwrap();
    let _listener = TcpListener::bind(("127.0.0.1", port)).unwrap();

    let run = project.run_in(Path::new(ROOT_DIRECTORY), &["up", "--instance", &name]);

    assert_eq!(run.status, 5, "{}", run.stderr);
}

#[test]
fn should_leave_the_other_instances_alone_when_down_targets_one_by_name() {
    let (project, name) = registered_project_running_an_app();
    let worktree = project.add_worktree("other");
    worktree.run(&["up"]);
    project.run(&["up"]);

    let run = project.run_in(Path::new(ROOT_DIRECTORY), &["down", "--instance", &name]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        project.machine().systemd_units(),
        vec![(
            format!("devslot-app-{}.service", name_of(&worktree)),
            "active".to_owned()
        )]
    );
}
