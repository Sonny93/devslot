//! The automatic cleanup through the built binary: refused removals tried
//! again, requests taken back, and instances without a worktree stopped.
#![cfg(unix)]

mod support;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use support::{Machine, Project, Run};

const TEST_SLOTS: &str = "[ports]\nfirst = 20000\nwidth = 50\nslots = 40\n";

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

fn input_for(event: &str, fields: &Value) -> String {
    let mut input = json!({
        "session_id": "session",
        "transcript_path": "/tmp/transcript.jsonl",
        "hook_event_name": event,
    });
    for (key, value) in fields.as_object().unwrap() {
        input[key] = value.clone();
    }
    input.to_string()
}

fn git(directory: &Path, arguments: &[&str]) {
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(arguments)
        .current_dir(directory)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap();
    assert!(status.success(), "git {arguments:?}");
}

impl Sandbox {
    fn machine(&self) -> &Machine {
        self.main.machine()
    }

    fn main_path(&self) -> PathBuf {
        self.main.path().canonicalize().unwrap()
    }

    fn worktree_path(&self, name: &str) -> PathBuf {
        let repository = self.main_path().file_name().unwrap().to_owned();
        self.root
            .path()
            .canonicalize()
            .unwrap()
            .join(repository)
            .join(name)
    }

    fn hook(&self, event: &str, name: &str, fields: &Value) -> Run {
        self.main.run_hook(event, &input_for(name, fields), &[])
    }

    fn created(&self, name: &str) -> PathBuf {
        let fields = json!({"cwd": self.main_path(), "name": name});
        let run = self.hook("worktree-create", "WorktreeCreate", &fields);
        assert_eq!(run.status, 0, "{}", run.stderr);
        self.worktree_path(name)
    }

    fn ask_to_remove(&self, path: &Path) -> Run {
        let fields = json!({"worktree_path": path});
        self.hook("worktree-remove", "WorktreeRemove", &fields)
    }

    /// A worktree whose removal was asked for and refused because it is locked.
    fn refused_because_locked(&self, name: &str) -> PathBuf {
        let path = self.created(name);
        git(
            &self.main_path(),
            &["worktree", "lock", path.to_str().unwrap()],
        );
        assert_eq!(self.ask_to_remove(&path).status, 1);
        path
    }

    fn unlock(&self, path: &Path) {
        git(
            &self.main_path(),
            &["worktree", "unlock", path.to_str().unwrap()],
        );
    }

    /// Runs the cleanup as its service does, after forgetting when each case
    /// was last tried.
    fn clean_up(&self) -> Run {
        self.clean_up_with(&[])
    }

    fn clean_up_with(&self, environment: &[(&str, &str)]) -> Run {
        let attempts = self.machine().state_directory().join("worktrees/attempts");
        let _ = std::fs::remove_dir_all(attempts);
        let run = self.main.run_with(&["internal", "cleanup"], environment);
        assert_eq!(run.status, 0, "{}", run.stderr);
        run
    }

    /// Forgets the session the command just run records from its parent: under
    /// Claude Code, that lease alone would keep the worktree.
    fn forget_sessions(&self) {
        let _ = std::fs::remove_dir_all(self.machine().state_directory().join("leases"));
    }

    fn launched_cleanups(&self) -> usize {
        self.machine()
            .systemd_calls()
            .iter()
            .filter(|call| call.contains("--unit=devslot-cleanup-"))
            .count()
    }
}

#[test]
fn should_remove_only_the_refused_worktree_once_it_is_unlocked() {
    let sandbox = sandbox();
    let neighbour = sandbox.created("feat-2");
    let path = sandbox.refused_because_locked("feat");
    let names = sandbox.machine().instance_names();

    sandbox.unlock(&path);
    sandbox.clean_up();

    assert!(!path.exists());
    assert!(neighbour.join("dev.compose.yml").exists());
    assert_eq!(sandbox.machine().instance_names().len(), names.len() - 1);
}

#[test]
fn should_remove_the_worktree_and_keep_an_unmerged_branch() {
    let sandbox = sandbox();
    let path = sandbox.created("feat");
    git(&path, &["commit", "-q", "--allow-empty", "-m", "work"]);
    git(
        &sandbox.main_path(),
        &["worktree", "lock", path.to_str().unwrap()],
    );
    sandbox.ask_to_remove(&path);

    sandbox.unlock(&path);
    sandbox.clean_up();

    assert!(!path.exists());
    git(
        &sandbox.main_path(),
        &["rev-parse", "--verify", "-q", "refs/heads/feat"],
    );
}

#[test]
fn should_keep_the_worktree_when_work_was_committed_since_the_refusal() {
    let sandbox = sandbox();
    let path = sandbox.refused_because_locked("feat");

    git(&path, &["commit", "-q", "--allow-empty", "-m", "work"]);
    sandbox.unlock(&path);
    sandbox.clean_up();

    assert!(path.exists());
    assert!(sandbox.main.run(&["ls"]).stdout.contains("locked by git"));
    assert_eq!(sandbox.launched_cleanups(), 0);
}

#[test]
fn should_keep_the_worktree_when_git_is_told_not_to_look_at_an_edited_file() {
    let sandbox = sandbox();
    let path = sandbox.refused_because_locked("feat");
    git(
        &path,
        &["update-index", "--skip-worktree", "dev.compose.yml"],
    );
    std::fs::write(path.join("dev.compose.yml"), "services: {}\n").unwrap();

    sandbox.unlock(&path);
    sandbox.clean_up();

    assert!(path.join("dev.compose.yml").exists());
}

#[test]
fn should_keep_the_worktree_while_it_holds_uncommitted_work_and_remove_it_once_undone() {
    let sandbox = sandbox();
    let path = sandbox.created("feat");
    std::fs::write(path.join("notes.txt"), "unsaved").unwrap();
    assert_eq!(sandbox.ask_to_remove(&path).status, 1);

    sandbox.clean_up();
    let is_kept_with_work = path.join("notes.txt").exists();
    std::fs::remove_file(path.join("notes.txt")).unwrap();
    sandbox.clean_up();

    assert!(is_kept_with_work);
    assert!(!path.exists());
}

#[test]
fn should_keep_the_worktree_while_a_program_runs_in_it_and_remove_it_once_ended() {
    let sandbox = sandbox();
    let path = sandbox.refused_because_locked("feat");
    let mut program = Command::new("sleep")
        .arg("60")
        .current_dir(&path)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    sandbox.unlock(&path);

    sandbox.clean_up();
    let is_kept_while_running = path.exists();
    program.kill().unwrap();
    program.wait().unwrap();
    sandbox.clean_up();

    assert!(is_kept_while_running);
    assert!(!path.exists());
}

#[test]
fn should_keep_the_worktree_when_a_session_started_in_it_since_the_refusal() {
    let sandbox = sandbox();
    let path = sandbox.refused_because_locked("feat");

    sandbox.hook("session-start", "SessionStart", &json!({"cwd": path}));
    sandbox.unlock(&path);
    sandbox.clean_up();

    assert!(path.exists());
}

#[test]
fn should_keep_the_worktree_when_a_session_entered_it_by_path_since_the_refusal() {
    let sandbox = sandbox();
    let path = sandbox.refused_because_locked("feat");
    let fields = json!({
        "cwd": sandbox.main_path(),
        "tool_name": "EnterWorktree",
        "tool_input": {"path": path},
    });

    sandbox.hook("pre-tool-use", "PreToolUse", &fields);
    sandbox.unlock(&path);
    sandbox.clean_up();

    assert!(path.exists());
}

#[test]
fn should_keep_the_worktree_when_its_instance_was_started_since_the_refusal() {
    let sandbox = sandbox();
    let path = sandbox.refused_because_locked("feat");

    let up = sandbox.main.run_in(&path, &["up"]);
    sandbox.forget_sessions();
    sandbox.unlock(&path);
    sandbox.clean_up();

    assert_eq!(up.status, 0, "{}", up.stderr);
    assert!(path.exists());
}

#[test]
fn should_keep_the_worktree_when_its_instance_was_reset_since_the_refusal() {
    let sandbox = sandbox();
    let path = sandbox.refused_because_locked("feat");

    let reset = sandbox.main.run_in(&path, &["reset"]);
    sandbox.forget_sessions();
    sandbox.unlock(&path);
    sandbox.clean_up();

    assert_eq!(reset.status, 0, "{}", reset.stderr);
    assert!(path.exists());
}

#[test]
fn should_keep_the_worktree_when_a_command_was_run_in_it_since_the_refusal() {
    let sandbox = sandbox();
    let path = sandbox.refused_because_locked("feat");

    let run = sandbox.main.run_in(&path, &["run", "--", "true"]);
    sandbox.forget_sessions();
    sandbox.unlock(&path);
    sandbox.clean_up();

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(path.exists());
}

#[test]
fn should_launch_the_cleanup_from_the_listing_only_when_something_is_due() {
    let sandbox = sandbox();
    sandbox.created("feat-2");
    sandbox.main.run(&["ls"]);
    let launched_with_nothing_due = sandbox.launched_cleanups();

    sandbox.refused_because_locked("feat");
    sandbox.main.run(&["ls"]);

    assert_eq!(launched_with_nothing_due, 0);
    assert_eq!(sandbox.launched_cleanups(), 1);
}

#[test]
fn should_stop_and_keep_the_data_of_an_instance_whose_worktree_is_gone() {
    let sandbox = sandbox();
    let neighbour = sandbox.created("feat-2");
    let path = sandbox.created("feat");
    let names = sandbox.machine().instance_names();
    let gone = names
        .iter()
        .find(|name| name.contains("-feat-") && !name.contains("-feat-2-"))
        .unwrap();
    for name in &names {
        sandbox
            .machine()
            .put_unit(&format!("devslot-app-{name}.service"), "active");
    }
    let containers = sandbox.machine().write_scratch("containers", "c1\nc2\n");
    std::fs::remove_dir_all(&path).unwrap();
    sandbox.machine().clear_docker_log();

    sandbox.clean_up_with(&[("DOCKER_FAKE_CONTAINERS", containers.to_str().unwrap())]);

    let stopped_units: Vec<String> = sandbox
        .machine()
        .systemd_calls()
        .into_iter()
        .filter(|call| call.starts_with("--user stop "))
        .collect();
    let docker = sandbox.machine().docker_log();
    assert_eq!(
        stopped_units,
        vec![format!("--user stop devslot-app-{gone}.service")]
    );
    assert!(
        docker.iter().any(|call| call.ends_with("stop c1 c2")),
        "{docker:?}"
    );
    assert!(
        !docker.iter().any(|call| call.contains(" rm ")),
        "{docker:?}"
    );
    assert_eq!(sandbox.machine().instance_names(), names);
    assert!(neighbour.exists());
}
