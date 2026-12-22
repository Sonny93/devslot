#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `ds init`, the findings of `ds doctor` about a repository to set up or with
//! several remotes, and the session start line that proposes the setup.

mod support;

use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use support::{Project, Run, TEST_SLOTS};

const SETUP_LINE_START: &str = "this repository is not set up for devslot.";
const RUN_COMMAND: &str = "pnpm install && pnpm dev";
const INIT: [&str; 5] = ["init", "--run", RUN_COMMAND, "--web-port", "WEB_PORT"];
const APP_MANIFEST: &str = r#"{"scripts": {"dev": "vite"}}"#;
const COMPOSE: &str = "services:\n  db:\n    image: postgres\n";

fn repository(files: &[(&str, &str)]) -> Project {
    let project = Project::empty();
    for (name, content) in files {
        project.write(name, content);
    }
    project.initialize_git_and_commit(".env\n");
    project
}

fn app() -> Project {
    repository(&[("package.json", APP_MANIFEST)])
}

fn worktree_of(main: &Project) -> Project {
    main.add_worktree("feature-x")
}

fn assert_refused(run: &Run, reason: &str) {
    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains(reason), "{}", run.stderr);
    assert!(run.stderr.contains("nothing was written"), "{}", run.stderr);
}

fn status_of(directory: &Path) -> String {
    let output = Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=all"])
        .current_dir(directory)
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

fn commit_config(project: &Project) {
    project.git(&["add", "devslot.toml"]);
    project.git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.com",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-q",
        "--no-verify",
        "-m",
        "add devslot.toml",
    ]);
}

#[test]
fn should_write_only_the_configuration_when_initialising_an_app() {
    let project = app();

    let run = project.run(&INIT);

    assert_eq!(run.status, 0, "{}", run.stderr);
    let path = project.path().canonicalize().unwrap().join("devslot.toml");
    assert!(
        run.stdout.contains(path.to_str().unwrap()),
        "{}",
        run.stdout
    );
    assert_eq!(
        project.read("devslot.toml"),
        "run = \"pnpm install && pnpm dev\"\n\n[ports]\nextra = [\"WEB_PORT\"]\n\n[web]\nport = \"WEB_PORT\"\n"
    );
    assert_eq!(status_of(project.path()), "?? devslot.toml\n");
    assert_eq!(project.machine().docker_log(), Vec::<String>::new());
    assert_eq!(run.stderr, "");
}

#[test]
fn should_refuse_when_the_configuration_already_exists() {
    let project = app();
    project.write("devslot.toml", "run = \"serve\"\n");

    let run = project.run(&INIT);

    assert_refused(&run, "already exists");
    assert_eq!(project.read("devslot.toml"), "run = \"serve\"\n");
}

#[test]
fn should_refuse_and_follow_nothing_when_the_configuration_is_a_symlink() {
    let project = app();
    symlink("elsewhere.toml", project.path().join("devslot.toml")).unwrap();

    let run = project.run(&INIT);

    assert_refused(&run, "already exists");
    assert!(!project.path().join("elsewhere.toml").exists());
}

#[test]
fn should_refuse_in_a_worktree_when_the_main_checkout_has_the_configuration() {
    let main = app();
    let worktree = worktree_of(&main);
    main.write("devslot.toml", "run = \"serve\"\n");

    let run = worktree.run(&INIT);

    assert_refused(&run, "git rebase <base>");
    assert!(!worktree.exists("devslot.toml"));
}

#[test]
fn should_refuse_without_a_command_when_there_is_an_app_script_or_no_compose() {
    let with_script = repository(&[("package.json", APP_MANIFEST), ("compose.yaml", COMPOSE)]);
    let without_compose = repository(&[]);

    let with_script_run = with_script.run(&["init"]);
    let without_compose_run = without_compose.run(&["init"]);

    assert_refused(&with_script_run, "package.json has a dev script");
    assert_refused(&without_compose_run, "there is no compose file");
    assert!(!with_script.exists("devslot.toml"));
    assert!(!without_compose.exists("devslot.toml"));
}

#[test]
fn should_refuse_when_the_loader_would_not_read_the_content() {
    let project = app();

    for arguments in [
        ["init", "--run", " ", "--web-port", "WEB_PORT"],
        ["init", "--run", "serve", "--web-port", "WEB"],
        ["init", "--run", "serve", "--web-port", "A PORT"],
    ] {
        let run = project.run(&arguments);

        assert_refused(&run, "devslot.toml");
        assert!(!project.exists("devslot.toml"), "{arguments:?}");
    }
}

#[test]
fn should_write_a_comment_and_warn_when_there_is_only_a_compose_file() {
    let project = repository(&[("compose.yaml", COMPOSE)]);

    let run = project.run(&["init"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(project.read("devslot.toml").starts_with("# devslot"));
    assert_eq!(project.read("devslot.toml").lines().count(), 1);
    assert!(run.stderr.contains("only starts the compose services"));
    assert!(run.stderr.contains("--run"), "{}", run.stderr);
}

#[test]
fn should_initialise_the_main_checkout_when_the_worktree_guard_covers_it() {
    let project = app();
    let temporary_root = std::env::temp_dir().canonicalize().unwrap();
    project.machine().write_global_config(&format!(
        "{TEST_SLOTS}[worktrees]\nrequire = [\"{}/**\"]\n",
        temporary_root.display()
    ));
    let input = json!({
        "session_id": "session",
        "hook_event_name": "PreToolUse",
        "cwd": project.path(),
        "tool_name": "Bash",
        "tool_input": {"command": "ds init --run serve"},
    });

    let hook = project.run_hook("pre-tool-use", &input.to_string(), &[]);
    let run = project.run(&INIT);

    assert!(!hook.stdout.contains("deny"), "{}", hook.stdout);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(project.exists("devslot.toml"));
}

#[test]
fn should_start_the_app_in_a_new_worktree_when_the_configuration_is_committed() {
    let main = app();
    assert_eq!(main.run(&["init", "--run", "serve"]).status, 0);
    commit_config(&main);
    let worktree = worktree_of(&main);

    let run = worktree.run(&["up"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(worktree.exists("devslot.toml"));
    assert_eq!(worktree.machine().systemd_units().len(), 1);
}

#[test]
fn should_bring_the_configuration_to_the_remote_base_when_a_worktree_is_landed() {
    let main = app();
    main.git(&["branch", "-M", "main"]);
    let remote = tempfile::tempdir().unwrap();
    main.git(&["init", "-q", "--bare", remote.path().to_str().unwrap()]);
    main.git(&["remote", "add", "origin", remote.path().to_str().unwrap()]);
    main.git(&["push", "-q", "-u", "origin", "main"]);
    let worktree = worktree_of(&main);
    assert_eq!(worktree.run(&["init", "--run", "serve"]).status, 0);
    commit_config(&worktree);

    let run = worktree.run(&["worktree", "land", "--onto", "main"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    let output = Command::new("git")
        .args(["show", "main:devslot.toml"])
        .current_dir(remote.path())
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "run = \"serve\"\n"
    );
}

fn session_start(project: &Project) -> String {
    let input = json!({
        "session_id": "session",
        "hook_event_name": "SessionStart",
        "cwd": project.path(),
    });
    let run = project.run_hook("session-start", &input.to_string(), &[]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    run.stdout
}

fn has_setup_line(project: &Project) -> bool {
    session_start(project).contains(SETUP_LINE_START)
}

fn write_auto(project: &Project, key: &str, path: &Path) {
    project.machine().write_global_config(&format!(
        "{TEST_SLOTS}[auto]\n{key} = [\"{}\"]\n",
        path.display()
    ));
}

#[test]
fn should_propose_the_setup_in_the_main_checkout_and_its_worktrees_when_unregistered() {
    let main = app();
    write_auto(&main, "include", Path::new("/nowhere"));
    let worktree = worktree_of(&main);

    assert!(has_setup_line(&main));
    assert!(has_setup_line(&worktree));
    assert_eq!(main.machine().instance_names(), Vec::<String>::new());
    assert_eq!(main.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_not_propose_the_setup_when_configured_or_without_any_sign_of_an_app() {
    let configured = app();
    configured.write("devslot.toml", "run = \"serve\"\n");
    let library = repository(&[("package.json", r#"{"scripts": {"test": "vitest"}}"#)]);

    assert!(!has_setup_line(&configured));
    assert!(!has_setup_line(&library));
}

#[test]
fn should_not_propose_the_setup_when_exclude_covers_the_main_checkout() {
    let main = app();
    let worktree = worktree_of(&main);
    write_auto(&main, "exclude", &main.path().canonicalize().unwrap());

    assert!(!has_setup_line(&main));
    assert!(!has_setup_line(&worktree));
}

#[test]
fn should_not_propose_the_setup_when_the_main_checkout_is_opted_out() {
    let main = app();
    let worktree = worktree_of(&main);
    assert_eq!(main.run(&["rm"]).status, 0);

    assert!(!has_setup_line(&main));
    assert!(!has_setup_line(&worktree));
}

#[test]
fn should_keep_proposing_the_setup_when_only_a_worktree_is_opted_out() {
    let main = app();
    let worktree = worktree_of(&main);
    assert_eq!(worktree.run(&["rm"]).status, 0);

    assert!(has_setup_line(&main));
}

fn doctor_findings(project: &Project, check: &str) -> Vec<Value> {
    let run = project.doctor(&["doctor", "--json"]);
    let report: Value = serde_json::from_str(&run.stdout).expect(&run.stderr);
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|finding| finding["check"] == check)
        .cloned()
        .collect()
}

#[test]
fn should_report_a_missing_setup_and_write_nothing_when_doctor_runs() {
    let project = app();

    let findings = doctor_findings(&project, "setup_missing");
    let text = project.doctor(&["doctor"]).stdout;

    assert_eq!(findings.len(), 1);
    assert!(
        text.contains("\n              run = \"<command>\""),
        "{text}"
    );
    assert_eq!(status_of(project.path()), "");
}

#[test]
fn should_report_no_missing_setup_when_the_project_is_configured() {
    let project = app();
    project.write("devslot.toml", "run = \"serve\"\n");

    assert_eq!(
        doctor_findings(&project, "setup_missing"),
        Vec::<Value>::new()
    );
}

fn two_remotes() -> Project {
    let project = app();
    project.git(&["branch", "-M", "main"]);
    project.git(&[
        "remote",
        "add",
        "origin",
        "https://secret@example.com/a.git",
    ]);
    project.git(&["remote", "add", "fork", "https://example.com/b.git"]);
    project
}

#[test]
fn should_name_the_remotes_and_no_url_when_none_is_chosen() {
    let project = two_remotes();

    let findings = doctor_findings(&project, "push_remote_ambiguous");

    assert_eq!(findings.len(), 1);
    let message = findings[0]["message"].as_str().unwrap();
    assert!(message.contains("fork, origin"), "{message}");
    assert!(message.contains("remote.pushDefault"), "{message}");
    assert!(!message.contains("example.com"), "{message}");
}

#[test]
fn should_say_nothing_about_remotes_when_one_is_chosen_or_push_is_off() {
    for chosen in ["remote.pushDefault", "branch.main.pushRemote"] {
        let project = two_remotes();
        project.git(&["config", chosen, "fork"]);

        assert_eq!(
            doctor_findings(&project, "push_remote_ambiguous"),
            Vec::<Value>::new(),
            "{chosen}"
        );
    }
    let project = two_remotes();
    project.write("devslot.toml", "[land]\npush = false\n");

    assert_eq!(
        doctor_findings(&project, "push_remote_ambiguous"),
        Vec::<Value>::new()
    );
}
