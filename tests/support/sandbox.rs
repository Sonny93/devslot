//! A main checkout with a commit and a worktrees folder of its own, and the
//! git calls the worktree tests make, without the user's git configuration.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::json;

use super::{Project, Run, TEST_SLOTS};

pub struct Sandbox {
    pub main: Project,
    pub root: tempfile::TempDir,
}

pub fn sandbox() -> Sandbox {
    let main = Project::from_scenario("template");
    main.initialize_git_and_commit(".env\n");
    let root = tempfile::tempdir().unwrap();
    main.machine().write_global_config(&format!(
        "{TEST_SLOTS}[worktrees]\nroot = \"{}\"\n",
        root.path().display()
    ));
    Sandbox { main, root }
}

pub fn git_command(directory: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new("git");
    command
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
        .env("GIT_CONFIG_NOSYSTEM", "1");
    command
}

pub fn git_output(directory: &Path, arguments: &[&str]) -> String {
    let output = git_command(directory, arguments).output().unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

pub fn git_run(directory: &Path, arguments: &[&str]) {
    let status = git_command(directory, arguments).status().unwrap();
    assert!(status.success(), "git {arguments:?}");
}

pub fn commit_file(directory: &Path, name: &str, content: &str) {
    std::fs::write(directory.join(name), content).unwrap();
    git_run(directory, &["add", name]);
    git_run(directory, &["commit", "-q", "--no-verify", "-m", name]);
}

impl Sandbox {
    pub fn main_path(&self) -> PathBuf {
        self.main.path().canonicalize().unwrap()
    }

    pub fn main_branch(&self) -> String {
        git_output(&self.main_path(), &["symbolic-ref", "--short", "HEAD"])
    }

    /// The worktree `name` as the `WorktreeCreate` hook makes it.
    pub fn created(&self, name: &str) -> PathBuf {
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
        assert!(self.root.path().exists());
        PathBuf::from(run.stdout.trim())
    }

    /// Runs `ds worktree add` with `arguments` from the main checkout.
    pub fn add(&self, arguments: &[&str]) -> Run {
        let mut command = vec!["worktree", "add"];
        command.extend(arguments);
        self.main.run_in(&self.main_path(), &command)
    }

    /// The path printed by a `ds worktree add` that worked.
    pub fn added(&self, arguments: &[&str]) -> PathBuf {
        let run = self.add(arguments);
        assert_eq!(run.status, 0, "{}", run.stderr);
        PathBuf::from(run.stdout.trim())
    }

    pub fn land_in(&self, directory: &Path, arguments: &[&str]) -> Run {
        let mut command = vec!["worktree", "land"];
        command.extend(arguments);
        self.main.run_in(directory, &command)
    }

    pub fn commit_of(&self, reference: &str) -> String {
        git_output(
            &self.main_path(),
            &["rev-parse", "--verify", "-q", reference],
        )
    }

    pub fn recorded_base(&self, branch: &str) -> String {
        let key = format!("branch.{branch}.devslotBase");
        git_output(&self.main_path(), &["config", "--get", &key])
    }
}
