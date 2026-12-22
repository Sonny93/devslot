//! `ds worktree rm --id` through the built binary: leftovers of the worktrees
//! root, and worktrees without an instance.
#![cfg(unix)]

mod support;

use std::os::unix::fs::PermissionsExt as _;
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

fn created_in(project: &Project, name: &str) {
    let input = json!({
        "session_id": "session",
        "transcript_path": "/tmp/transcript.jsonl",
        "hook_event_name": "WorktreeCreate",
        "cwd": project.path().canonicalize().unwrap(),
        "name": name,
    });
    let run = project.run_hook("worktree-create", &input.to_string(), &[]);
    assert_eq!(run.status, 0, "{}", run.stderr);
}

/// Makes a worktree of `project` a leftover: git forgets it, and only its empty
/// folder stays.
fn forget_and_empty(project: &Project, path: &Path) {
    std::fs::remove_dir_all(path).unwrap();
    project.git(&["worktree", "prune"]);
    std::fs::create_dir_all(path.join("empty/below")).unwrap();
}

fn folder_of(project: &Project) -> String {
    let main = project.path().canonicalize().unwrap();
    main.file_name().unwrap().to_str().unwrap().to_owned()
}

impl Sandbox {
    fn machine(&self) -> &Machine {
        self.main.machine()
    }

    fn worktree_path_of(&self, project: &Project, name: &str) -> PathBuf {
        self.root
            .path()
            .canonicalize()
            .unwrap()
            .join(folder_of(project))
            .join(name)
    }

    fn created(&self, name: &str) -> PathBuf {
        created_in(&self.main, name);
        self.worktree_path_of(&self.main, name)
    }

    /// A folder of the worktrees root that git never knew.
    fn stray(&self, name: &str, files: &[&str]) -> PathBuf {
        let path = self.worktree_path_of(&self.main, name);
        std::fs::create_dir_all(&path).unwrap();
        for file in files {
            std::fs::write(path.join(file), "kept").unwrap();
        }
        path
    }

    fn checkout_at(&self, path: &Path) -> Value {
        let run = self.main.run(&["ls", "--json"]);
        let listing: Value = serde_json::from_str(&run.stdout).unwrap();
        listing["projects"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|project| project["checkouts"].as_array().unwrap())
            .find(|checkout| checkout["path"] == path.to_str().unwrap())
            .unwrap_or_else(|| panic!("{} is not listed: {listing}", path.display()))
            .clone()
    }

    fn id_of(&self, path: &Path) -> String {
        self.checkout_at(path)["id"].as_str().unwrap().to_owned()
    }

    fn remove(&self, id: &str, arguments: &[&str]) -> Run {
        let mut all = vec!["worktree", "rm", "--id", id];
        all.extend_from_slice(arguments);
        self.main.run(&all)
    }

    fn instance_at(&self, path: &Path) -> String {
        self.checkout_at(path)["instance"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}

fn containers_and_volumes_of(sandbox: &Sandbox, instances: &[&str]) -> (PathBuf, PathBuf) {
    let listing = |prefix: &str| {
        let lines: Vec<String> = instances
            .iter()
            .map(|name| format!("{prefix}-{name}\t{name}"))
            .collect();
        lines.join("\n") + "\n"
    };
    (
        sandbox
            .machine()
            .write_scratch("containers", &listing("container")),
        sandbox
            .machine()
            .write_scratch("volumes", &listing("volume")),
    )
}

#[test]
fn should_delete_an_empty_leftover_and_only_the_data_of_its_instance() {
    let sandbox = sandbox();
    let neighbour = sandbox.created("feat-2");
    let path = sandbox.created("feat");
    let other = Project::from_scenario_on(sandbox.main.machine(), "template");
    other.initialize_git_and_commit(".env\n");
    created_in(&other, "feat");
    let other_path = sandbox.worktree_path_of(&other, "feat");
    let name = sandbox.instance_at(&path);
    let kept = [
        sandbox.instance_at(&neighbour),
        sandbox.instance_at(&other_path),
    ];
    forget_and_empty(&sandbox.main, &path);
    let (containers, volumes) = containers_and_volumes_of(&sandbox, &[&name, &kept[0], &kept[1]]);
    let id = sandbox.id_of(&path);
    let is_empty = sandbox.checkout_at(&path)["is_empty"].clone();
    sandbox.machine().clear_docker_log();

    let run = sandbox.main.run_with(
        &["worktree", "rm", "--id", &id, "--yes"],
        &[
            ("DOCKER_FAKE_CONTAINERS", containers.to_str().unwrap()),
            ("DOCKER_FAKE_VOLUMES", volumes.to_str().unwrap()),
        ],
    );

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(is_empty, true);
    assert!(!path.exists());
    assert!(neighbour.join("dev.compose.yml").exists());
    assert!(other_path.join("dev.compose.yml").exists());
    let names = sandbox.machine().instance_names();
    assert!(!names.contains(&name));
    assert!(kept.iter().all(|instance| names.contains(instance)));
    let changes: Vec<String> = sandbox
        .machine()
        .docker_log()
        .into_iter()
        .filter(|call| call.contains(" rm ") || call.contains(" stop "))
        .collect();
    assert!(
        changes
            .iter()
            .any(|call| call.contains(&format!("volume-{name}"))),
        "{changes:?}"
    );
    for instance in &kept {
        assert!(
            changes
                .iter()
                .all(|call| !call.ends_with(instance.as_str())),
            "{changes:?}"
        );
    }
}

#[test]
fn should_delete_a_leftover_with_files_only_when_forced() {
    let sandbox = sandbox();
    let neighbour = sandbox.stray("old feat's-2", &["notes.txt"]);
    let path = sandbox.stray("old feat's", &["notes.txt"]);
    let id = sandbox.id_of(&path);
    let is_empty = sandbox.checkout_at(&path)["is_empty"].clone();

    let refused = sandbox.remove(&id, &["--yes"]);
    let is_kept = path.join("notes.txt").exists();
    let forced = sandbox.remove(&id, &["--yes", "--force"]);

    assert_eq!(is_empty, false);
    assert_eq!(refused.status, 1);
    assert!(refused.stdout.contains("notes.txt"), "{}", refused.stdout);
    assert!(
        refused.stderr.contains(&format!("rm --id {id} --force")),
        "{}",
        refused.stderr
    );
    assert!(is_kept);
    assert_eq!(forced.status, 0, "{}", forced.stderr);
    assert!(!path.exists());
    assert!(neighbour.join("notes.txt").exists());
}

#[test]
fn should_remove_nothing_for_an_identifier_or_a_preview_that_no_longer_holds() {
    let sandbox = sandbox();
    let path = sandbox.stray("left", &[]);
    let id = sandbox.id_of(&path);
    let preview = sandbox.remove(&id, &["--dry-run", "--json"]);
    let preview: Value = serde_json::from_str(&preview.stdout).unwrap();
    let digest = preview["digest"].as_str().unwrap();

    let unknown = sandbox.remove("0123456789abcdef", &["--yes"]);
    let name = sandbox.remove("template-feat", &["--yes"]);
    std::fs::create_dir(path.join("later")).unwrap();
    let stale = sandbox.remove(&id, &["--yes", "--json", "--expect", digest]);
    let is_kept = path.exists();
    let fresh = sandbox.remove(&id, &["--yes", "--json"]);

    assert_eq!(preview["removable"], true);
    assert!(preview["empty_folders"].as_u64().unwrap() >= 1);
    assert_eq!(unknown.status, 4, "{}", unknown.stderr);
    assert_eq!(name.status, 2, "{}", name.stderr);
    assert_eq!(stale.status, 1, "{}", stale.stderr);
    assert!(is_kept);
    assert_eq!(fresh.status, 0, "{}", fresh.stderr);
    assert!(!path.exists());
}

#[test]
fn should_refuse_the_button_as_soon_as_the_leftover_holds_a_file() {
    let sandbox = sandbox();
    let path = sandbox.stray("left", &["notes.txt"]);
    let id = sandbox.id_of(&path);

    let run = sandbox.remove(&id, &["--yes", "--json"]);

    let report: Value = serde_json::from_str(&run.stdout).unwrap();
    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stdout.contains("holds_files"), "{report}");
    assert!(path.join("notes.txt").exists());
}

#[test]
fn should_refuse_a_leftover_holding_a_repository_even_when_forced() {
    let sandbox = sandbox();
    let path = sandbox.stray("left", &[]);
    std::fs::create_dir_all(path.join("deep/inner/.git")).unwrap();
    let id = sandbox.id_of(&path);

    let run = sandbox.remove(&id, &["--yes", "--force"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(
        run.stderr.contains("holds a git repository"),
        "{}",
        run.stderr
    );
    assert!(path.join("deep/inner/.git").exists());
}

#[test]
fn should_refuse_a_leftover_where_a_program_runs() {
    let sandbox = sandbox();
    let path = sandbox.stray("left", &[]);
    let id = sandbox.id_of(&path);
    let mut program = Command::new("sleep")
        .arg("30")
        .current_dir(&path)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();

    let run = sandbox.remove(&id, &["--yes"]);
    program.kill().unwrap();
    program.wait().unwrap();

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("sleep"), "{}", run.stderr);
    assert!(path.exists());
}

#[test]
fn should_keep_a_leftover_written_to_while_its_instance_stops() {
    let sandbox = sandbox();
    let path = sandbox.created("feat");
    let name = sandbox.instance_at(&path);
    forget_and_empty(&sandbox.main, &path);
    std::fs::write(path.join("previewed"), "kept").unwrap();
    let (containers, volumes) = containers_and_volumes_of(&sandbox, &[&name]);
    let id = sandbox.id_of(&path);
    let late = path.join("shutdown.log");
    sandbox.machine().clear_docker_log();

    let run = sandbox.main.run_with(
        &["worktree", "rm", "--id", &id, "--force", "--yes"],
        &[
            ("DOCKER_FAKE_CONTAINERS", containers.to_str().unwrap()),
            ("DOCKER_FAKE_VOLUMES", volumes.to_str().unwrap()),
            ("DOCKER_FAKE_STOP_WRITES", late.to_str().unwrap()),
        ],
    );

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("as it was previewed"), "{}", run.stderr);
    assert!(late.exists() && path.join("previewed").exists());
    assert!(sandbox.machine().instance_names().contains(&name));
    assert!(
        sandbox
            .machine()
            .docker_log()
            .iter()
            .all(|call| !call.contains("volume rm")),
    );
}

#[test]
fn should_keep_the_data_when_the_folder_cannot_be_deleted() {
    let sandbox = sandbox();
    let path = sandbox.created("feat");
    let name = sandbox.instance_at(&path);
    forget_and_empty(&sandbox.main, &path);
    let (_, volumes) = containers_and_volumes_of(&sandbox, &[&name]);
    let id = sandbox.id_of(&path);
    let parent = path.parent().unwrap().to_path_buf();
    std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o500)).unwrap();
    sandbox.machine().clear_docker_log();

    let run = sandbox.main.run_with(
        &["worktree", "rm", "--id", &id, "--yes"],
        &[("DOCKER_FAKE_VOLUMES", volumes.to_str().unwrap())],
    );
    std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o700)).unwrap();

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(
        run.stderr.contains("data of its instance is kept"),
        "{}",
        run.stderr
    );
    assert!(sandbox.machine().instance_names().contains(&name));
    assert!(
        sandbox
            .machine()
            .docker_log()
            .iter()
            .all(|call| !call.contains("volume rm")),
    );
}

#[test]
fn should_remove_a_worktree_without_instance_by_its_identifier() {
    let sandbox = sandbox();
    let neighbour = sandbox.worktree_path_of(&sandbox.main, "by-hand-2");
    let path = sandbox.worktree_path_of(&sandbox.main, "by-hand");
    for (folder, branch) in [(&neighbour, "by-hand-2"), (&path, "by-hand")] {
        sandbox.main.git(&[
            "worktree",
            "add",
            "-q",
            "-b",
            branch,
            folder.to_str().unwrap(),
        ]);
    }
    let id = sandbox.id_of(&path);

    let run = sandbox.remove(&id, &["--yes"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(!path.exists());
    assert!(neighbour.join(".git").exists());
}

#[test]
fn should_never_remove_a_clone() {
    let sandbox = sandbox();
    let path = sandbox.worktree_path_of(&sandbox.main, "copy");
    let origin = "https://example.test/repo.git";
    sandbox.main.git(&["remote", "add", "origin", origin]);
    sandbox.main.git(&[
        "clone",
        "-q",
        sandbox.main.path().to_str().unwrap(),
        path.to_str().unwrap(),
    ]);
    sandbox.main.git(&[
        "-C",
        path.to_str().unwrap(),
        "remote",
        "set-url",
        "origin",
        origin,
    ]);
    let id = sandbox.id_of(&path);

    let run = sandbox.remove(&id, &["--yes", "--force"]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("a clone"), "{}", run.stderr);
    assert!(path.join(".git").exists());
}
