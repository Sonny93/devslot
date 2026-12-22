#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `ds worktree rm` end to end: real git in temp folders, the fake docker, a
//! pretend machine whose config points the worktrees folder into a temp
//! folder, and real child processes that the tests spawn themselves.

mod support;

use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::json;
use support::{Project, Run, TEST_SLOTS};

const TERMINATED: i32 = 15;
const WAIT_LIMIT: Duration = Duration::from_secs(10);

struct Sandbox {
    main: Project,
    root: tempfile::TempDir,
}

fn sandbox() -> Sandbox {
    let main = Project::from_scenario("template");
    main.initialize_git_and_commit(".env\n");
    let root = tempfile::tempdir().unwrap();
    main.machine().write_global_config(&format!(
        "{TEST_SLOTS}[worktrees]\nroot = \"{}\"\n",
        root.path().display()
    ));
    Sandbox { main, root }
}

fn git_output(directory: &Path, arguments: &[&str]) -> String {
    let output = Command::new("git")
        .args(arguments)
        .current_dir(directory)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn commit_in(directory: &Path) {
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "--no-verify",
            "--allow-empty",
            "-m",
            "work",
        ])
        .current_dir(directory)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap();
    assert!(status.success());
}

impl Sandbox {
    fn main_path(&self) -> PathBuf {
        self.main.path().canonicalize().unwrap()
    }

    fn expected_path(&self, name: &str) -> PathBuf {
        let repository = self.main_path().file_name().unwrap().to_owned();
        self.root
            .path()
            .canonicalize()
            .unwrap()
            .join(repository)
            .join(name)
    }

    fn created(&self, name: &str) -> PathBuf {
        let input = json!({
            "session_id": "session",
            "transcript_path": "/tmp/transcript.jsonl",
            "hook_event_name": "WorktreeCreate",
            "cwd": self.main_path(),
            "name": name,
        })
        .to_string();
        let run = self.main.run_hook("worktree-create", &input, &[]);
        assert_eq!(run.status, 0, "{}", run.stderr);
        self.expected_path(name)
    }

    fn remove(&self, arguments: &[&str]) -> Run {
        let mut command = vec!["worktree", "rm"];
        command.extend(arguments);
        self.main.run(&command)
    }

    fn instance_name_of(&self, path: &Path) -> String {
        let registry = self.main.machine().read_registry();
        let table = registry
            .split("[[instance]]")
            .find(|table| table.contains(path.to_str().unwrap()))
            .unwrap();
        table
            .lines()
            .find_map(|line| line.trim().strip_prefix("name = \""))
            .and_then(|rest| rest.strip_suffix('"'))
            .unwrap()
            .to_owned()
    }
}

fn spawn_sleeper(directory: &Path, instance: Option<&str>) -> Child {
    let mut command = Command::new("sleep");
    command
        .arg("60")
        .current_dir(directory)
        .env_remove("DEVSLOT_INSTANCE")
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(instance) = instance {
        command.env("DEVSLOT_INSTANCE", instance);
    }
    command.spawn().unwrap()
}

fn wait_for_exit(child: &mut Child) -> Option<std::process::ExitStatus> {
    let started = Instant::now();
    while started.elapsed() < WAIT_LIMIT {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

#[test]
fn should_refuse_without_a_terminal_and_without_yes_and_change_nothing() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    sandbox.main.machine().clear_docker_log();

    let run = sandbox.remove(&["feature-x"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(
        run.stderr
            .contains("ds: error: ds worktree rm deletes data; run it in a terminal or pass --yes")
    );
    assert!(path.exists());
    assert_eq!(sandbox.main.machine().instance_names().len(), 1);
    assert_eq!(sandbox.main.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_show_what_would_be_removed_before_asking() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let name = sandbox.instance_name_of(&path);

    let run = sandbox.remove(&["feature-x"]);

    assert!(
        run.stdout
            .contains(&format!("worktree:             {}", path.display()))
    );
    assert!(run.stdout.contains("branch:               feature-x"));
    assert!(
        run.stdout
            .contains(&format!("instance:             {name}"))
    );
    assert!(run.stdout.contains("uncommitted changes:  0"));
    assert!(run.stdout.contains("commits found nowhere else: 0"));
    assert!(
        run.stdout
            .contains("ignored files (.env, local databases, uploads) are deleted too")
    );
}

#[test]
fn should_refuse_a_worktree_with_uncommitted_changes_without_force() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    std::fs::write(path.join("notes.txt"), "work in progress").unwrap();
    sandbox.main.machine().clear_docker_log();

    let run = sandbox.remove(&["feature-x", "--yes"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stdout.contains("uncommitted changes:  1"));
    assert!(run.stderr.contains("1 uncommitted change(s)"));
    assert!(run.stderr.contains("pass --force"));
    assert!(path.join("notes.txt").exists());
    assert_eq!(sandbox.main.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_remove_a_worktree_with_uncommitted_changes_when_forced() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    std::fs::write(path.join("notes.txt"), "work in progress").unwrap();

    let run = sandbox.remove(&["feature-x", "--yes", "--force"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(!path.exists());
}

#[test]
fn should_refuse_a_detached_head_with_commits_found_nowhere_else_without_force() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    git_output(&path, &["switch", "-q", "--detach"]);
    commit_in(&path);

    let run = sandbox.remove(&["feature-x", "--yes"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stdout.contains("commits found nowhere else: 1"));
    assert!(run.stderr.contains("1 commit(s) found nowhere else"));
    assert!(path.exists());
}

#[test]
fn should_not_count_the_commits_of_a_branch_that_is_kept() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    commit_in(&path);

    let run = sandbox.remove(&["feature-x", "--yes"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stdout.contains("commits found nowhere else: 0"));
    assert_eq!(
        git_output(&sandbox.main_path(), &["branch", "--list", "feature-x"]),
        "feature-x"
    );
}

#[test]
fn should_remove_a_clean_worktree_by_name_and_keep_the_neighbour_instance() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let neighbour = sandbox.created("feature-y");
    let name = sandbox.instance_name_of(&path);
    let neighbour_name = sandbox.instance_name_of(&neighbour);
    let containers = sandbox
        .main
        .machine()
        .write_scratch("containers.txt", "abc123\n");
    sandbox.main.machine().clear_docker_log();

    let run = sandbox.main.run_with(
        &["worktree", "rm", "feature-x", "--yes"],
        &[("DOCKER_FAKE_CONTAINERS", containers.to_str().unwrap())],
    );

    let log = sandbox.main.machine().docker_log().join("\n");
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(log.contains(&format!(
        "ps -aq --filter label=com.docker.compose.project={name}"
    )));
    assert!(log.contains("rm -f -v abc123"));
    assert!(!log.contains(&neighbour_name));
    assert!(!path.exists());
    assert!(neighbour.exists());
    assert_eq!(
        sandbox.main.machine().instance_names(),
        vec![neighbour_name]
    );
    assert_eq!(
        git_output(&sandbox.main_path(), &["branch", "--list", "feature-x"]),
        ""
    );
}

#[test]
fn should_remove_a_worktree_given_by_path() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");

    let run = sandbox.remove(&[path.to_str().unwrap(), "--yes"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(!path.exists());
    assert_eq!(
        sandbox.main.machine().instance_names(),
        Vec::<String>::new()
    );
}

#[test]
fn should_print_only_the_json_object_when_docker_names_the_containers_it_removes() {
    let sandbox = sandbox();
    sandbox.created("feature-x");
    let digest = preview_of(&sandbox, "feature-x")["digest"]
        .as_str()
        .unwrap()
        .to_owned();
    let containers = sandbox
        .main
        .machine()
        .write_scratch("containers.txt", "abc123\n");

    let run = sandbox.main.run_with(
        &[
            "worktree",
            "rm",
            "feature-x",
            "--yes",
            "--json",
            &format!("--expect={digest}"),
        ],
        &[("DOCKER_FAKE_CONTAINERS", containers.to_str().unwrap())],
    );

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(json_of(&run)["outcome"], "removed");
}

#[test]
fn should_refuse_a_locked_worktree_and_call_neither_docker_nor_the_registry() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    sandbox
        .main
        .git(&["worktree", "lock", path.to_str().unwrap()]);
    let registry = sandbox.main.machine().read_registry();
    sandbox.main.machine().clear_docker_log();

    let run = sandbox.remove(&["feature-x", "--yes", "--force"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains(&format!(
        "ds: unlock it with git worktree unlock, then delete again. Git locked this worktree and nothing was deleted: git worktree unlock '{}'",
        path.display()
    )));
    assert!(path.exists());
    assert_eq!(sandbox.main.machine().read_registry(), registry);
    assert_eq!(sandbox.main.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_refuse_a_copied_folder_that_git_does_not_list_and_keep_its_instance() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let copy = path.with_file_name("feature-x-copy");
    let copied = Command::new("cp")
        .arg("-a")
        .arg(&path)
        .arg(&copy)
        .status()
        .unwrap();
    assert!(copied.success());
    let ensured = sandbox.main.run_in(&copy, &["ensure"]);
    assert_eq!(ensured.status, 0, "{}", ensured.stderr);
    assert_eq!(sandbox.main.machine().instance_names().len(), 2);
    sandbox.main.machine().clear_docker_log();

    let run = sandbox.remove(&[copy.to_str().unwrap(), "--yes", "--force"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("is not the root of a linked worktree"));
    assert!(copy.exists());
    assert_eq!(sandbox.main.machine().instance_names().len(), 2);
    assert_eq!(sandbox.main.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_refuse_the_main_checkout_given_by_path() {
    let sandbox = sandbox();
    sandbox.main.run(&["run", "--", "true"]);
    sandbox.main.machine().clear_docker_log();

    let run = sandbox.remove(&[sandbox.main_path().to_str().unwrap(), "--yes", "--force"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("is not the root of a linked worktree"));
    assert!(sandbox.main_path().join("dev.compose.yml").exists());
    assert_eq!(sandbox.main.machine().instance_names().len(), 1);
    assert_eq!(sandbox.main.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_refuse_a_folder_inside_a_worktree() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    std::fs::create_dir(path.join("inside")).unwrap();

    let run = sandbox.remove(&[path.join("inside").to_str().unwrap(), "--yes"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(path.join("inside").exists());
}

#[test]
fn should_exit_1_when_no_worktree_has_the_name() {
    let sandbox = sandbox();

    let run = sandbox.remove(&["missing", "--yes"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("does not exist"));
}

#[test]
fn should_exit_2_when_the_name_is_not_valid() {
    let sandbox = sandbox();

    let run = sandbox.remove(&["a..b", "--yes"]);

    assert_eq!(run.status, 2, "{}", run.stderr);
    assert!(run.stderr.contains("is not valid"));
}

#[test]
fn should_refuse_a_worktree_that_another_program_uses_without_force_and_change_nothing() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let mut bystander = spawn_sleeper(&path, None);

    let run = sandbox.remove(&["feature-x", "--yes"]);

    let bystander_alive = bystander.try_wait().unwrap().is_none();
    let _ = bystander.kill();
    let _ = bystander.wait();
    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(bystander_alive);
    assert!(path.exists());
    assert!(run.stdout.contains(&format!(
        "In use (blocks removal without --force): {} (sleep)",
        bystander.id()
    )));
    assert!(run.stderr.contains("pass --force"));
    assert!(
        sandbox
            .main
            .machine()
            .read_registry()
            .contains(path.to_str().unwrap())
    );
}

#[test]
fn should_stop_the_processes_of_the_instance_and_leave_the_other_ones_running() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let name = sandbox.instance_name_of(&path);
    let mut owned = spawn_sleeper(&path, Some(&name));
    let mut bystander = spawn_sleeper(&path, None);
    let mut foreign = spawn_sleeper(&path, Some("other-instance-1234"));

    let run = sandbox.remove(&["feature-x", "--yes", "--force"]);

    let owned_status = wait_for_exit(&mut owned);
    let bystander_alive = bystander.try_wait().unwrap().is_none();
    let foreign_alive = foreign.try_wait().unwrap().is_none();
    let _ = bystander.kill();
    let _ = foreign.kill();
    let _ = owned.kill();
    let _ = bystander.wait();
    let _ = foreign.wait();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        owned_status.and_then(|status| status.signal()),
        Some(TERMINATED)
    );
    assert!(bystander_alive);
    assert!(foreign_alive);
    assert!(
        run.stderr
            .contains(&format!("ds: stopped {} (sleep)", owned.id()))
    );
    assert!(run.stderr.contains("ds: still running in "));
    assert!(run.stderr.contains(&format!("{} (sleep)", bystander.id())));
    assert!(
        run.stdout
            .contains(&format!("processes to stop:    {} (sleep)", owned.id()))
    );
}

fn json_of(run: &Run) -> serde_json::Value {
    serde_json::from_str(&run.stdout)
        .unwrap_or_else(|error| panic!("stdout is not one JSON object ({error}): {:?}", run.stdout))
}

fn preview_of(sandbox: &Sandbox, name: &str) -> serde_json::Value {
    let run = sandbox.remove(&[name, "--dry-run", "--json"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    json_of(&run)
}

#[test]
fn should_preview_a_clean_worktree_as_removable_and_change_nothing() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let name = sandbox.instance_name_of(&path);
    sandbox.main.machine().clear_docker_log();

    let preview = preview_of(&sandbox, "feature-x");

    assert_eq!(preview["version"], 1);
    assert_eq!(preview["path"], path.to_str().unwrap());
    assert_eq!(preview["instance"], name);
    assert_eq!(
        preview["branch"],
        json!({"name": "feature-x", "will_be_deleted": true})
    );
    assert_eq!(preview["removable"], true);
    assert_eq!(preview["blockers"], json!([]));
    assert_eq!(preview["deletes_ignored_files"], true);
    assert_eq!(preview["shared_databases"], json!([]));
    assert_eq!(preview["digest"].as_str().unwrap().len(), 16);
    assert!(path.exists());
    assert_eq!(sandbox.main.machine().docker_log(), Vec::<String>::new());
    assert_eq!(sandbox.main.machine().instance_names().len(), 1);
}

#[test]
fn should_preview_uncommitted_changes_and_lost_commits_as_blockers_with_exit_0() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    git_output(&path, &["switch", "-q", "--detach"]);
    commit_in(&path);
    std::fs::write(path.join("notes.txt"), "work in progress").unwrap();

    let preview = preview_of(&sandbox, "feature-x");

    assert_eq!(preview["removable"], false);
    assert_eq!(preview["branch"], serde_json::Value::Null);
    assert_eq!(
        preview["blockers"],
        json!([
            {"code": "uncommitted_changes", "count": 1},
            {"code": "unreachable_commits", "count": 1},
        ])
    );
}

#[test]
fn should_preview_a_program_in_use_as_a_process_blocker() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let mut bystander = spawn_sleeper(&path, None);

    let preview = preview_of(&sandbox, "feature-x");

    let _ = bystander.kill();
    let _ = bystander.wait();
    assert_eq!(preview["removable"], false);
    assert_eq!(
        preview["blockers"],
        json!([{"code": "process", "pid": bystander.id(), "comm": "sleep"}])
    );
}

#[test]
fn should_preview_a_locked_worktree_and_the_main_checkout_as_blockers() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    sandbox
        .main
        .git(&["worktree", "lock", path.to_str().unwrap()]);

    let locked = preview_of(&sandbox, "feature-x");
    let main_run = sandbox.remove(&[sandbox.main_path().to_str().unwrap(), "--dry-run", "--json"]);

    assert_eq!(locked["blockers"], json!([{"code": "locked"}]));
    assert_eq!(main_run.status, 0, "{}", main_run.stderr);
    assert_eq!(
        json_of(&main_run)["blockers"],
        json!([{"code": "main_checkout"}])
    );
    assert_eq!(json_of(&main_run)["removable"], false);
}

#[test]
fn should_preview_a_worktree_git_cannot_examine_as_unexamined_and_not_removable() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let git_folder = git_output(&path, &["rev-parse", "--absolute-git-dir"]);
    std::fs::write(Path::new(&git_folder).join("index"), "not an index").unwrap();

    let preview = preview_of(&sandbox, "feature-x");

    assert_eq!(preview["removable"], false);
    assert_eq!(preview["blockers"], json!([{"code": "unexamined"}]));
}

#[test]
fn should_refuse_json_without_yes_or_dry_run_with_a_usage_error() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");

    let run = sandbox.remove(&["feature-x", "--json"]);

    assert_eq!(run.status, 2, "{}", run.stderr);
    assert_eq!(run.stdout, "");
    assert!(path.exists());
}

#[test]
fn should_remove_by_instance_name_and_keep_the_neighbour_of_the_same_project() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let neighbour = sandbox.created("feature-y");
    let name = sandbox.instance_name_of(&path);
    let neighbour_name = sandbox.instance_name_of(&neighbour);
    sandbox.main.machine().clear_docker_log();

    let run = sandbox.remove(&["--instance", &name, "--yes", "--json"]);

    let log = sandbox.main.machine().docker_log().join("\n");
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(json_of(&run)["outcome"], "removed");
    assert_eq!(json_of(&run)["branch"], "deleted");
    assert!(!path.exists());
    assert!(!log.contains(&neighbour_name));
    assert!(neighbour.exists());
    assert_eq!(
        sandbox.main.machine().instance_names(),
        vec![neighbour_name]
    );
    assert!(
        git_output(&sandbox.main_path(), &["branch", "--list", "feature-y"]).contains("feature-y")
    );
}

#[test]
fn should_exit_4_when_no_instance_has_the_name_and_remove_nothing() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");

    let run = sandbox.remove(&["--instance", "no-such-instance", "--yes", "--json"]);

    assert_eq!(run.status, 4, "{}", run.stderr);
    assert!(path.exists());
}

#[test]
fn should_never_force_a_removal_by_instance_name_or_with_json() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let name = sandbox.instance_name_of(&path);

    let by_instance = sandbox.remove(&["--instance", &name, "--yes", "--force"]);
    let with_json = sandbox.remove(&["feature-x", "--yes", "--json", "--force"]);
    let with_a_name_too = sandbox.remove(&["feature-x", "--instance", &name, "--yes"]);

    assert_eq!(by_instance.status, 2, "{}", by_instance.stderr);
    assert_eq!(with_json.status, 2, "{}", with_json.stderr);
    assert_eq!(with_a_name_too.status, 2, "{}", with_a_name_too.stderr);
    assert!(path.exists());
}

#[test]
fn should_refuse_in_json_with_the_first_blocker_and_keep_the_worktree() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    std::fs::write(path.join("notes.txt"), "work in progress").unwrap();
    sandbox.main.machine().clear_docker_log();

    let run = sandbox.remove(&["feature-x", "--yes", "--json"]);

    let report = json_of(&run);
    assert_eq!(run.status, 1, "{}", run.stderr);
    assert_eq!(report["outcome"], "refused");
    assert_eq!(report["code"], "uncommitted_changes");
    assert_eq!(
        report["blockers"],
        json!([{"code": "uncommitted_changes", "count": 1}])
    );
    assert!(path.join("notes.txt").exists());
    assert_eq!(sandbox.main.machine().docker_log(), Vec::<String>::new());
}

#[test]
fn should_refuse_in_json_a_worktree_git_cannot_examine() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let git_folder = git_output(&path, &["rev-parse", "--absolute-git-dir"]);
    std::fs::write(Path::new(&git_folder).join("index"), "not an index").unwrap();

    let run = sandbox.remove(&["feature-x", "--yes", "--json"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert_eq!(json_of(&run)["code"], "unexamined");
    assert!(path.exists());
}

#[test]
fn should_remove_when_the_expected_digest_is_still_the_one_of_the_preview() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let digest = preview_of(&sandbox, "feature-x")["digest"]
        .as_str()
        .unwrap()
        .to_owned();

    let run = sandbox.remove(&[
        "feature-x",
        "--yes",
        "--json",
        &format!("--expect={digest}"),
    ]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(json_of(&run)["outcome"], "removed");
    assert!(!path.exists());
}

#[test]
fn should_refuse_with_changed_when_the_worktree_was_recreated_under_the_same_name() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let digest = preview_of(&sandbox, "feature-x")["digest"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(sandbox.remove(&["feature-x", "--yes"]).status, 0);
    assert_eq!(sandbox.created("feature-x"), path);

    let run = sandbox.remove(&[
        "feature-x",
        "--yes",
        "--json",
        &format!("--expect={digest}"),
    ]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert_eq!(json_of(&run)["outcome"], "refused");
    assert_eq!(json_of(&run)["code"], "changed");
    assert!(path.exists());
}

#[test]
fn should_refuse_an_expect_that_is_not_a_digest_and_one_without_json() {
    let sandbox = sandbox();
    sandbox.created("feature-x");

    let malformed = sandbox.remove(&["feature-x", "--yes", "--json", "--expect=zz"]);
    let without_json = sandbox.remove(&["feature-x", "--yes", "--expect=0123456789abcdef"]);

    assert_eq!(malformed.status, 2, "{}", malformed.stderr);
    assert_eq!(without_json.status, 2, "{}", without_json.stderr);
}

#[test]
fn should_only_show_the_preview_with_dry_run_without_json() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    sandbox.main.machine().clear_docker_log();

    let run = sandbox.remove(&["feature-x", "--dry-run"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stdout.contains("branch:               feature-x"));
    assert!(path.exists());
    assert_eq!(sandbox.main.machine().docker_log(), Vec::<String>::new());
}

/// A worktree with an instance and a neighbour, its folder deleted by hand,
/// and a volume listing that holds one volume of each.
struct GoneWorktree {
    sandbox: Sandbox,
    path: PathBuf,
    name: String,
    neighbour_name: String,
    volumes: String,
}

fn gone_worktree() -> GoneWorktree {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let neighbour = sandbox.created("feature-y");
    let name = sandbox.instance_name_of(&path);
    let neighbour_name = sandbox.instance_name_of(&neighbour);
    let listing = format!("{name}_data\t{name}\n{neighbour_name}_data\t{neighbour_name}\n");
    let volumes = sandbox
        .main
        .machine()
        .write_scratch("volumes.txt", &listing)
        .display()
        .to_string();
    std::fs::remove_dir_all(&path).unwrap();
    sandbox.main.machine().clear_docker_log();
    GoneWorktree {
        sandbox,
        path,
        name,
        neighbour_name,
        volumes,
    }
}

impl GoneWorktree {
    fn remove_with_volumes(&self, arguments: &[&str]) -> Run {
        let mut command = vec!["worktree", "rm"];
        command.extend(arguments);
        self.sandbox
            .main
            .run_with(&command, &[("DOCKER_FAKE_VOLUMES", &self.volumes)])
    }

    fn instance_count(&self) -> usize {
        self.sandbox.main.machine().instance_names().len()
    }
}

#[test]
fn should_delete_what_a_gone_instance_left_and_keep_its_neighbour_and_branch() {
    let gone = gone_worktree();

    let run = gone.remove_with_volumes(&["--instance", &gone.name, "--yes"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    let listed = format!("volumes:              {}_data\n", gone.name);
    assert!(run.stdout.contains(&listed), "{}", run.stdout);
    let machine = gone.sandbox.main.machine();
    let log = machine.docker_log().join("\n");
    assert!(
        log.contains(&format!("volume rm {}_data", gone.name)),
        "{log}"
    );
    assert!(!log.contains(&gone.neighbour_name), "{log}");
    assert_eq!(machine.instance_names(), vec![gone.neighbour_name.clone()]);
    let main = gone.sandbox.main_path();
    assert_ne!(git_output(&main, &["branch", "--list", "feature-x"]), "");
    assert!(main.join(".git/worktrees/feature-x").exists());
}

#[test]
fn should_ask_before_deleting_what_is_left_of_a_gone_instance_given_by_path() {
    let gone = gone_worktree();

    let run = gone.remove_with_volumes(&[gone.path.to_str().unwrap()]);

    assert_ne!(run.status, 0, "{}", run.stderr);
    assert!(run.stdout.contains("(folder missing)"), "{}", run.stdout);
    assert_eq!(gone.instance_count(), 2);
}

#[test]
fn should_forget_a_gone_instance_without_asking_when_nothing_is_left() {
    let gone = gone_worktree();

    let run = gone.sandbox.remove(&["feature-x"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(gone.instance_count(), 1);
}

#[test]
fn should_preview_what_a_gone_instance_left_as_json() {
    let gone = gone_worktree();

    let run = gone.remove_with_volumes(&["--instance", &gone.name, "--dry-run", "--json"]);

    let preview = json_of(&run);
    assert_eq!(preview["folder"], "missing");
    assert_eq!(preview["removable"], true);
    assert_eq!(preview["branch"], serde_json::Value::Null);
    assert_eq!(
        preview["remains"],
        json!({"containers": [], "volumes": [format!("{}_data", gone.name)], "app": null})
    );
}

#[test]
fn should_refuse_as_changed_when_the_remains_differ_from_the_preview() {
    let gone = gone_worktree();
    let dry_run = ["--instance", &gone.name, "--dry-run", "--json"];
    let preview = json_of(&gone.sandbox.remove(&dry_run));
    let expect = format!("--expect={}", preview["digest"].as_str().unwrap());

    let run = gone.remove_with_volumes(&["--instance", &gone.name, "--yes", "--json", &expect]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert_eq!(json_of(&run)["code"], "changed");
    assert_eq!(gone.instance_count(), 2);
}

#[test]
fn should_refuse_as_changed_when_the_folder_came_back_after_the_preview() {
    let gone = gone_worktree();
    let dry_run = ["--instance", &gone.name, "--dry-run", "--json"];
    let preview = json_of(&gone.remove_with_volumes(&dry_run));
    let expect = format!("--expect={}", preview["digest"].as_str().unwrap());
    std::fs::create_dir(&gone.path).unwrap();

    let run = gone.remove_with_volumes(&["--instance", &gone.name, "--yes", "--json", &expect]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert_eq!(json_of(&run)["code"], "changed");
    assert_eq!(gone.instance_count(), 2);
}

#[test]
fn should_report_unexamined_when_docker_cannot_list_what_is_left() {
    let gone = gone_worktree();

    let run = gone.sandbox.main.run_with(
        &[
            "worktree",
            "rm",
            "--instance",
            &gone.name,
            "--dry-run",
            "--json",
        ],
        &[("DOCKER_FAKE_FAIL_COMMANDS", "volume_ls")],
    );

    let preview = json_of(&run);
    assert_eq!(preview["removable"], false);
    assert_eq!(preview["blockers"], json!([{"code": "unexamined"}]));
}

#[test]
fn should_keep_the_error_and_delete_nothing_when_a_dangling_symlink_took_the_path() {
    let gone = gone_worktree();
    std::os::unix::fs::symlink("/nonexistent/target", &gone.path).unwrap();

    let run = gone.remove_with_volumes(&["--instance", &gone.name, "--yes"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("does not exist"), "{}", run.stderr);
    assert_eq!(gone.instance_count(), 2);
}

#[test]
fn should_refuse_an_instance_whose_folder_is_now_a_symlink_to_another_instance() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let neighbour = sandbox.created("feature-y");
    let name = sandbox.instance_name_of(&path);
    let neighbour_name = sandbox.instance_name_of(&neighbour);
    git_output(
        &sandbox.main_path(),
        &["worktree", "remove", "--force", path.to_str().unwrap()],
    );
    std::os::unix::fs::symlink(&neighbour, &path).unwrap();
    sandbox.main.machine().clear_docker_log();

    let run = sandbox.remove(&["--instance", &name, "--yes", "--json"]);

    let log = sandbox.main.machine().docker_log().join("\n");
    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(neighbour.exists());
    assert!(!log.contains(&neighbour_name));
    assert!(
        sandbox
            .main
            .machine()
            .instance_names()
            .contains(&neighbour_name)
    );
}

#[test]
fn should_stop_what_devslot_launched_for_a_gone_instance_and_nothing_else() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let name = sandbox.instance_name_of(&path);
    let elsewhere = tempfile::tempdir().unwrap();
    let mut launched = Command::new("sleep")
        .arg("60")
        .env("DEVSLOT_RUN", &name)
        .current_dir(elsewhere.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut shell = spawn_sleeper(elsewhere.path(), Some(&name));
    std::fs::remove_dir_all(&path).unwrap();

    let run = sandbox.remove(&[path.to_str().unwrap(), "--yes"]);

    let launched_status = wait_for_exit(&mut launched);
    let is_shell_alive = shell.try_wait().unwrap().is_none();
    let _ = launched.kill();
    let _ = shell.kill();
    let _ = launched.wait();
    let _ = shell.wait();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(launched_status.is_some());
    assert!(is_shell_alive);
}

#[test]
fn should_refuse_to_remove_a_gone_instance_while_a_program_runs_in_its_folder() {
    let sandbox = sandbox();
    let path = sandbox.created("feature-x");
    let mut worker = spawn_sleeper(&path, None);
    std::fs::remove_dir_all(&path).unwrap();

    let run = sandbox.remove(&[path.to_str().unwrap(), "--yes"]);

    let is_worker_alive = worker.try_wait().unwrap().is_none();
    let _ = worker.kill();
    let _ = worker.wait();
    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains(&worker.id().to_string()));
    assert!(is_worker_alive);
    assert_eq!(sandbox.main.machine().instance_names().len(), 1);
}
