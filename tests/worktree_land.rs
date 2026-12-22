#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `ds worktree land` end to end: real git in temp folders, a worktree
//! created by the real hook (so the base is recorded), and a pretend machine.

mod support;

use std::path::{Path, PathBuf};

use support::Run;
use support::sandbox::{Sandbox, commit_file, git_command, git_output, git_run, sandbox};

const LOCAL_NOTE: &str = "my own notes\n";

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// The commits of both branches, to check a refusal changed neither.
struct Heads {
    main: String,
    worktree: String,
}

trait LandSandbox {
    fn heads(&self, worktree: &Path) -> Heads;
    fn write_local_note(&self);
    fn assert_untouched(&self, worktree: &Path, before: &Heads);
}

impl LandSandbox for Sandbox {
    fn heads(&self, worktree: &Path) -> Heads {
        Heads {
            main: git_output(&self.main_path(), &["rev-parse", &self.main_branch()]),
            worktree: git_output(worktree, &["rev-parse", "HEAD"]),
        }
    }

    fn write_local_note(&self) {
        std::fs::write(self.main_path().join("notes.txt"), LOCAL_NOTE).unwrap();
    }

    fn assert_untouched(&self, worktree: &Path, before: &Heads) {
        let after = self.heads(worktree);
        assert_eq!(after.main, before.main, "main branch moved");
        assert_eq!(after.worktree, before.worktree, "worktree branch moved");
        assert_eq!(read(&self.main_path().join("notes.txt")), LOCAL_NOTE);
    }
}

fn assert_refused(run: &Run, message: &str) {
    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains(message), "{}", run.stderr);
    assert_eq!(run.stdout, "");
}

#[test]
fn should_move_the_main_branch_forward_when_the_worktree_has_commits() {
    let sandbox = sandbox();
    let worktree = sandbox.created("feature-x");
    commit_file(&worktree, "one.txt", "1\n");
    commit_file(&worktree, "two.txt", "2\n");
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    let run = sandbox.land_in(&worktree, &[]);

    let after = sandbox.heads(&worktree);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(after.main, before.worktree);
    assert_eq!(after.worktree, before.worktree);
    assert_eq!(
        run.stdout,
        format!(
            "{} moved from {} to {} (2 commits)\nland: base=no-remote branch=no-remote remote-branch=kept(no-remote)\n",
            sandbox.main_branch(),
            &before.main[..7],
            &before.worktree[..7]
        )
    );
    assert_eq!(read(&sandbox.main_path().join("two.txt")), "2\n");
    assert_eq!(read(&sandbox.main_path().join("notes.txt")), LOCAL_NOTE);
}

#[test]
fn should_land_from_a_subfolder_when_the_worktree_has_commits() {
    let sandbox = sandbox();
    let worktree = sandbox.created("feature-x");
    std::fs::create_dir_all(worktree.join("deep/er")).unwrap();
    commit_file(&worktree, "one.txt", "1\n");

    let run = sandbox.land_in(&worktree.join("deep/er"), &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        git_output(&sandbox.main_path(), &["rev-parse", &sandbox.main_branch()]),
        git_output(&worktree, &["rev-parse", "HEAD"])
    );
}

#[test]
fn should_refuse_when_run_in_the_main_checkout() {
    let sandbox = sandbox();
    let worktree = sandbox.created("feature-x");
    commit_file(&worktree, "one.txt", "1\n");
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    let run = sandbox.land_in(&sandbox.main_path(), &[]);

    assert_refused(&run, "is the main checkout, not a linked worktree");
    sandbox.assert_untouched(&worktree, &before);
}

#[test]
fn should_refuse_when_run_outside_git() {
    let sandbox = sandbox();
    let outside = tempfile::tempdir().unwrap();

    let run = sandbox.land_in(outside.path(), &[]);

    assert_refused(&run, "is not inside a git repository");
}

#[test]
fn should_refuse_and_change_nothing_when_a_tracked_file_is_modified() {
    let sandbox = sandbox();
    let worktree = sandbox.created("feature-x");
    commit_file(&worktree, "one.txt", "1\n");
    std::fs::write(worktree.join("one.txt"), "edited\n").unwrap();
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    let run = sandbox.land_in(&worktree, &[]);

    assert_refused(
        &run,
        "1 uncommitted change(s) to tracked files; commit them first",
    );
    sandbox.assert_untouched(&worktree, &before);
    assert_eq!(read(&worktree.join("one.txt")), "edited\n");
}

#[test]
fn should_refuse_when_a_change_is_staged_but_not_committed() {
    let sandbox = sandbox();
    let worktree = sandbox.created("feature-x");
    commit_file(&worktree, "one.txt", "1\n");
    std::fs::write(worktree.join("one.txt"), "staged\n").unwrap();
    git_run(&worktree, &["add", "one.txt"]);
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    let run = sandbox.land_in(&worktree, &[]);

    assert_refused(&run, "uncommitted change(s) to tracked files");
    sandbox.assert_untouched(&worktree, &before);
}

#[test]
fn should_warn_and_land_when_only_untracked_files_are_left() {
    let sandbox = sandbox();
    let worktree = sandbox.created("feature-x");
    commit_file(&worktree, "one.txt", "1\n");
    std::fs::write(worktree.join("scratch.txt"), "draft\n").unwrap();

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(
        run.stderr
            .contains("ds: warning: 1 untracked file(s) in the worktree are not landed"),
        "{}",
        run.stderr
    );
    assert!(!sandbox.main_path().join("scratch.txt").exists());
    assert_eq!(
        git_output(&sandbox.main_path(), &["rev-parse", &sandbox.main_branch()]),
        git_output(&worktree, &["rev-parse", "HEAD"])
    );
}

#[test]
fn should_refuse_when_a_merge_is_in_progress_in_the_main_checkout() {
    let sandbox = sandbox();
    let worktree = sandbox.created("feature-x");
    commit_file(&worktree, "one.txt", "1\n");
    let main_head = git_output(&sandbox.main_path(), &["rev-parse", "HEAD"]);
    std::fs::write(
        sandbox.main_path().join(".git/MERGE_HEAD"),
        format!("{main_head}\n"),
    )
    .unwrap();
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    let run = sandbox.land_in(&worktree, &[]);

    assert_refused(&run, "a merge is in progress in the main checkout");
    sandbox.assert_untouched(&worktree, &before);
}

#[test]
fn should_refuse_and_change_nothing_when_the_base_moved() {
    let sandbox = sandbox();
    let worktree = sandbox.created("feature-x");
    commit_file(&worktree, "one.txt", "1\n");
    commit_file(&sandbox.main_path(), "moved.txt", "moved\n");
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    let run = sandbox.land_in(&worktree, &[]);

    assert_refused(
        &run,
        &format!(
            "the base moved: run `git rebase {}` here, resolve, commit, then run ds worktree land again",
            sandbox.main_branch()
        ),
    );
    sandbox.assert_untouched(&worktree, &before);
}

#[test]
fn should_refuse_when_no_base_is_recorded_and_onto_is_missing() {
    let sandbox = sandbox();
    let legacy = sandbox.main.add_worktree("legacy");
    commit_file(legacy.path(), "one.txt", "1\n");
    sandbox.write_local_note();
    let before = sandbox.heads(legacy.path());

    let run = sandbox.land_in(legacy.path(), &[]);

    assert_refused(&run, "pass --onto <branch>");
    sandbox.assert_untouched(legacy.path(), &before);
}

#[test]
fn should_land_on_the_branch_given_by_onto_when_no_base_is_recorded() {
    let sandbox = sandbox();
    let legacy = sandbox.main.add_worktree("legacy");
    commit_file(legacy.path(), "one.txt", "1\n");
    let base = sandbox.main_branch();

    let run = sandbox.land_in(legacy.path(), &["--onto", &base]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        git_output(&sandbox.main_path(), &["rev-parse", &base]),
        git_output(legacy.path(), &["rev-parse", "HEAD"])
    );
}

#[test]
fn should_prefer_onto_when_it_differs_from_the_recorded_base() {
    let sandbox = sandbox();
    let worktree = sandbox.created("feature-x");
    commit_file(&worktree, "one.txt", "1\n");
    git_run(
        &worktree,
        &["config", "branch.feature-x.devslotBase", "gone"],
    );
    let base = sandbox.main_branch();

    let run = sandbox.land_in(&worktree, &["--onto", &base]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        git_output(&sandbox.main_path(), &["rev-parse", &base]),
        git_output(&worktree, &["rev-parse", "HEAD"])
    );
}

#[test]
fn should_say_there_is_nothing_to_land_when_the_worktree_is_at_the_target() {
    let sandbox = sandbox();
    let worktree = sandbox.created("feature-x");
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stdout.contains("nothing to land"), "{}", run.stdout);
    sandbox.assert_untouched(&worktree, &before);
}

#[test]
fn should_forward_git_refusal_and_keep_local_edits_when_the_main_checkout_would_be_overwritten() {
    let sandbox = sandbox();
    commit_file(&sandbox.main_path(), "shared.txt", "original\n");
    let worktree = sandbox.created("feature-x");
    commit_file(&worktree, "shared.txt", "from the worktree\n");
    std::fs::write(sandbox.main_path().join("shared.txt"), "local edit\n").unwrap();
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    let run = sandbox.land_in(&worktree, &[]);

    assert_refused(&run, "would be overwritten by merge");
    assert!(run.stderr.contains("shared.txt"), "{}", run.stderr);
    sandbox.assert_untouched(&worktree, &before);
    assert_eq!(
        std::fs::read(sandbox.main_path().join("shared.txt")).unwrap(),
        b"local edit\n"
    );
}

#[test]
fn should_refuse_when_the_worktree_is_on_a_detached_head() {
    let sandbox = sandbox();
    let worktree = sandbox.created("feature-x");
    git_run(&worktree, &["checkout", "-q", "--detach"]);
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    let run = sandbox.land_in(&worktree, &[]);

    assert_refused(&run, "the worktree is on a detached HEAD");
    sandbox.assert_untouched(&worktree, &before);
}

#[test]
fn should_refuse_and_keep_the_file_when_the_branch_adds_a_path_ignored_in_the_main_checkout() {
    let sandbox = sandbox();
    commit_file(&sandbox.main_path(), ".gitignore", ".env\nsecrets.txt\n");
    let worktree = sandbox.created("feature-x");
    std::fs::write(worktree.join("secrets.txt"), "from the branch\n").unwrap();
    git_run(&worktree, &["add", "-f", "secrets.txt"]);
    git_run(&worktree, &["commit", "-q", "--no-verify", "-m", "secrets"]);
    std::fs::write(sandbox.main_path().join("secrets.txt"), "my secret\n").unwrap();
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    let run = sandbox.land_in(&worktree, &[]);

    assert_refused(
        &run,
        "the landing would overwrite secrets.txt in the main checkout",
    );
    assert!(!run.stderr.contains("my secret"), "{}", run.stderr);
    sandbox.assert_untouched(&worktree, &before);
    assert_eq!(
        std::fs::read(sandbox.main_path().join("secrets.txt")).unwrap(),
        b"my secret\n"
    );
}

#[test]
fn should_land_when_the_branch_adds_a_path_missing_from_the_main_checkout() {
    let sandbox = sandbox();
    commit_file(&sandbox.main_path(), ".gitignore", ".env\nsecrets.txt\n");
    let worktree = sandbox.created("feature-x");
    std::fs::write(worktree.join("secrets.txt"), "from the branch\n").unwrap();
    git_run(&worktree, &["add", "-f", "secrets.txt"]);
    git_run(&worktree, &["commit", "-q", "--no-verify", "-m", "secrets"]);

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        read(&sandbox.main_path().join("secrets.txt")),
        "from the branch\n"
    );
}

#[test]
fn should_refuse_and_keep_the_file_when_the_branch_adds_a_path_under_a_file_of_the_main_checkout() {
    let sandbox = sandbox();
    commit_file(&sandbox.main_path(), ".gitignore", ".env\ncache\n");
    let worktree = sandbox.created("feature-x");
    std::fs::write(worktree.join(".gitignore"), ".env\n").unwrap();
    git_run(&worktree, &["add", ".gitignore"]);
    std::fs::create_dir_all(worktree.join("cache")).unwrap();
    std::fs::write(worktree.join("cache/x"), "from the branch\n").unwrap();
    git_run(&worktree, &["add", "cache/x"]);
    git_run(&worktree, &["commit", "-q", "--no-verify", "-m", "cache"]);
    std::fs::write(sandbox.main_path().join("cache"), "my cached data\n").unwrap();
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    let run = sandbox.land_in(&worktree, &[]);

    assert_refused(
        &run,
        "the landing would overwrite cache in the main checkout",
    );
    sandbox.assert_untouched(&worktree, &before);
    assert_eq!(
        std::fs::read(sandbox.main_path().join("cache")).unwrap(),
        b"my cached data\n"
    );
}

fn replace_file_by_folder_in_worktree(worktree: &Path) {
    git_run(worktree, &["rm", "-q", "foo"]);
    std::fs::create_dir_all(worktree.join("foo")).unwrap();
    std::fs::write(worktree.join("foo/x"), "from the branch\n").unwrap();
    git_run(worktree, &["add", "foo/x"]);
    git_run(worktree, &["commit", "-q", "--no-verify", "-m", "folder"]);
}

#[test]
fn should_land_when_the_branch_replaces_a_tracked_file_by_a_folder() {
    let sandbox = sandbox();
    commit_file(&sandbox.main_path(), "foo", "tracked\n");
    let worktree = sandbox.created("feature-x");
    replace_file_by_folder_in_worktree(&worktree);

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        read(&sandbox.main_path().join("foo/x")),
        "from the branch\n"
    );
}

#[test]
fn should_let_git_refuse_and_keep_the_edit_when_the_replaced_tracked_file_is_modified() {
    let sandbox = sandbox();
    commit_file(&sandbox.main_path(), "foo", "tracked\n");
    let worktree = sandbox.created("feature-x");
    replace_file_by_folder_in_worktree(&worktree);
    std::fs::write(sandbox.main_path().join("foo"), "my edit\n").unwrap();
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    let run = sandbox.land_in(&worktree, &[]);

    assert_refused(&run, "would be overwritten by merge");
    sandbox.assert_untouched(&worktree, &before);
    assert_eq!(read(&sandbox.main_path().join("foo")), "my edit\n");
}

fn commit_added_file(worktree: &Path, relative: &str) {
    let file = worktree.join(relative);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "from the branch\n").unwrap();
    git_run(worktree, &["--literal-pathspecs", "add", relative]);
    git_run(worktree, &["commit", "-q", "--no-verify", "-m", "added"]);
}

fn ignore_in_main(sandbox: &Sandbox, pattern: &str) {
    let exclude = sandbox.main_path().join(".git/info/exclude");
    std::fs::write(exclude, format!("{pattern}\n")).unwrap();
}

fn assert_would_overwrite_and_untouched(
    sandbox: &Sandbox,
    worktree: &Path,
    before: &Heads,
    (file, content): (&str, &[u8]),
) {
    let run = sandbox.land_in(worktree, &[]);

    assert_refused(
        &run,
        &format!("the landing would overwrite {file} in the main checkout"),
    );
    sandbox.assert_untouched(worktree, before);
    assert_eq!(
        std::fs::read(sandbox.main_path().join(file)).unwrap(),
        content
    );
}

#[test]
fn should_refuse_when_the_replaced_file_was_untracked_in_the_main_checkout_and_holds_ignored_data()
{
    let sandbox = sandbox();
    commit_file(&sandbox.main_path(), "foo", "tracked\n");
    let worktree = sandbox.created("feature-x");
    replace_file_by_folder_in_worktree(&worktree);
    git_run(&sandbox.main_path(), &["rm", "-q", "--cached", "foo"]);
    ignore_in_main(&sandbox, "foo");
    std::fs::write(sandbox.main_path().join("foo"), "my ignored data\n").unwrap();
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    assert_would_overwrite_and_untouched(
        &sandbox,
        &worktree,
        &before,
        ("foo", b"my ignored data\n"),
    );
}

#[test]
fn should_refuse_when_an_ignored_file_stands_where_the_target_tracks_a_folder() {
    let sandbox = sandbox();
    commit_added_file(&sandbox.main_path(), "dir/y");
    let worktree = sandbox.created("feature-x");
    commit_added_file(&worktree, "dir/x");
    std::fs::remove_dir_all(sandbox.main_path().join("dir")).unwrap();
    ignore_in_main(&sandbox, "dir");
    std::fs::write(sandbox.main_path().join("dir"), "my ignored data\n").unwrap();
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    assert_would_overwrite_and_untouched(
        &sandbox,
        &worktree,
        &before,
        ("dir", b"my ignored data\n"),
    );
}

#[test]
fn should_refuse_when_a_file_named_like_a_pathspec_magic_is_ignored_in_the_main_checkout() {
    let sandbox = sandbox();
    let worktree = sandbox.created("feature-x");
    commit_added_file(&worktree, ":/x");
    ignore_in_main(&sandbox, ":");
    std::fs::write(sandbox.main_path().join(":"), "my ignored data\n").unwrap();
    sandbox.write_local_note();
    let before = sandbox.heads(&worktree);

    assert_would_overwrite_and_untouched(&sandbox, &worktree, &before, (":", b"my ignored data\n"));
}

const FEATURE: &str = "feature-x";

/// A bare repository standing in for the remote of the project.
struct Remote {
    directory: tempfile::TempDir,
}

impl Remote {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        git_run(directory.path(), &["init", "-q", "--bare"]);
        Self { directory }
    }

    fn path(&self) -> &Path {
        self.directory.path()
    }

    fn branch_commit(&self, branch: &str) -> String {
        let reference = format!("refs/heads/{branch}");
        git_command(self.path(), &["rev-parse", "--verify", "-q", &reference])
            .output()
            .map(|output| String::from_utf8(output.stdout).unwrap().trim().to_owned())
            .unwrap()
    }

    fn install_hook(&self, name: &str, script: &str) {
        let hooks = self.path().join("hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        support::install_executable(&hooks.join(name), script);
    }
}

trait RemoteSandbox {
    fn add_remote(&self, name: &str) -> Remote;
    fn connect(&self) -> Remote;
    fn write_local_config(&self, text: &str);
    fn land_with_remote(&self, worktree: &Path) -> Run;
}

impl RemoteSandbox for Sandbox {
    fn add_remote(&self, name: &str) -> Remote {
        let remote = Remote::new();
        let path = remote.path().display().to_string();
        git_run(&self.main_path(), &["remote", "add", name, &path]);
        remote
    }

    /// Adds `origin` and publishes the main branch there.
    fn connect(&self) -> Remote {
        let remote = self.add_remote("origin");
        let branch = self.main_branch();
        git_run(&self.main_path(), &["push", "-q", "origin", &branch]);
        remote
    }

    fn write_local_config(&self, text: &str) {
        std::fs::write(self.main_path().join("devslot.local.toml"), text).unwrap();
    }

    fn land_with_remote(&self, worktree: &Path) -> Run {
        self.land_in(worktree, &[])
    }
}

fn land_line(run: &Run) -> String {
    run.stdout
        .lines()
        .find(|line| line.starts_with("land: "))
        .unwrap_or_else(|| panic!("no land: line in {:?}", run.stdout))
        .to_owned()
}

fn push_branch_to(worktree: &Path, remote: &str, branch: &str) {
    let refspec = format!("HEAD:refs/heads/{branch}");
    git_run(worktree, &["push", "-q", remote, &refspec]);
}

#[test]
fn should_push_the_base_without_a_remote_branch_when_the_branch_is_not_on_the_remote() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        land_line(&run),
        "land: base=pushed branch=not-needed remote-branch=absent"
    );
    assert_eq!(
        remote.branch_commit(&sandbox.main_branch()),
        git_output(&worktree, &["rev-parse", "HEAD"])
    );
    assert_eq!(remote.branch_commit(FEATURE), "");
}

#[test]
fn should_delete_the_merged_remote_branch_and_leave_the_other_remote_branches_alone() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    push_branch_to(&worktree, "origin", FEATURE);
    push_branch_to(&worktree, "origin", "neighbour");
    commit_file(&worktree, "two.txt", "2\n");
    let neighbour = remote.branch_commit("neighbour");

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        land_line(&run),
        "land: base=pushed branch=not-needed remote-branch=deleted"
    );
    assert_eq!(remote.branch_commit(FEATURE), "");
    assert_eq!(remote.branch_commit("neighbour"), neighbour);
    assert_eq!(
        remote.branch_commit(&sandbox.main_branch()),
        git_output(&worktree, &["rev-parse", "HEAD"])
    );
}

#[test]
fn should_keep_the_remote_branch_when_another_branch_has_it_as_its_base() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    push_branch_to(&worktree, "origin", FEATURE);
    git_run(
        &sandbox.main_path(),
        &["config", "branch.child.devslotBase", FEATURE],
    );

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        land_line(&run),
        "land: base=pushed branch=not-needed remote-branch=kept(in-use)"
    );
    assert_ne!(remote.branch_commit(FEATURE), "");
}

#[test]
fn should_keep_the_remote_branch_when_another_branch_follows_it_as_its_upstream() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    push_branch_to(&worktree, "origin", FEATURE);
    let upstream = format!("refs/heads/{FEATURE}");
    git_run(
        &sandbox.main_path(),
        &["config", "branch.follower.merge", &upstream],
    );

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(
        land_line(&run),
        "land: base=pushed branch=not-needed remote-branch=kept(in-use)"
    );
    assert_ne!(remote.branch_commit(FEATURE), "");
}

#[test]
fn should_keep_the_remote_branch_when_it_has_a_commit_the_pushed_base_lacks() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    push_branch_to(&worktree, "origin", FEATURE);
    git_run(&worktree, &["reset", "-q", "--hard", "HEAD~1"]);
    commit_file(&worktree, "other.txt", "other\n");
    let before = remote.branch_commit(FEATURE);

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        land_line(&run),
        "land: base=pushed branch=not-needed remote-branch=kept(not-merged)"
    );
    assert_eq!(remote.branch_commit(FEATURE), before);
}

#[test]
fn should_keep_the_remote_branch_when_it_moves_between_the_read_and_the_deletion() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    let first_commit = git_output(&worktree, &["rev-parse", "HEAD"]);
    commit_file(&worktree, "one.txt", "1\n");
    push_branch_to(&worktree, "origin", FEATURE);
    let mover = sandbox.root.path().join("move-remote-branch.sh");
    support::install_executable(
        &mover,
        &format!(
            "#!/bin/sh\ngit-upload-pack \"$@\"\nstatus=$?\ngit --git-dir '{}' update-ref refs/heads/{FEATURE} {first_commit}\nexit $status\n",
            remote.path().display()
        ),
    );
    git_run(
        &sandbox.main_path(),
        &[
            "config",
            "remote.origin.uploadpack",
            &mover.display().to_string(),
        ],
    );

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        land_line(&run),
        "land: base=pushed branch=not-needed remote-branch=kept(lease)"
    );
    assert_eq!(remote.branch_commit(FEATURE), first_commit);
}

#[test]
fn should_exit_3_and_push_the_branch_when_the_remote_refuses_the_base() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    let base_before = remote.branch_commit(&sandbox.main_branch());
    remote.install_hook(
        "pre-receive",
        &format!(
            "#!/bin/sh\nwhile read old new ref; do\n  [ \"$ref\" = refs/heads/{} ] && exit 1\ndone\nexit 0\n",
            sandbox.main_branch()
        ),
    );

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 3, "{}", run.stderr);
    assert_eq!(
        land_line(&run),
        "land: base=not-pushed(rejected) branch=pushed remote-branch=kept(base-not-pushed)"
    );
    assert!(run.stderr.contains("[land] push = false"), "{}", run.stderr);
    assert_eq!(remote.branch_commit(&sandbox.main_branch()), base_before);
    assert_eq!(
        remote.branch_commit(FEATURE),
        git_output(&worktree, &["rev-parse", "HEAD"])
    );
}

#[test]
fn should_succeed_when_the_remote_base_already_holds_the_branch_after_a_refusal() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    let tip = git_output(&worktree, &["rev-parse", "HEAD"]);
    commit_file(&worktree, "later.txt", "later\n");
    let base_reference = format!("HEAD:refs/heads/{}", sandbox.main_branch());
    git_run(&worktree, &["push", "-q", "origin", &base_reference]);
    git_run(&worktree, &["reset", "-q", "--hard", &tip]);

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(
        land_line(&run).starts_with("land: base=pushed "),
        "{}",
        run.stdout
    );
    assert_ne!(remote.branch_commit(&sandbox.main_branch()), tip);
}

#[test]
fn should_exit_3_when_the_remote_base_moved_without_the_branch() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    let elsewhere = tempfile::tempdir().unwrap();
    let source = remote.path().display().to_string();
    let target = elsewhere.path().join("clone");
    let base = sandbox.main_branch();
    git_run(
        elsewhere.path(),
        &["clone", "-q", "-b", &base, &source, "clone"],
    );
    commit_file(&target, "theirs.txt", "theirs\n");
    git_run(&target, &["push", "-q", "origin", "HEAD"]);

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 3, "{}", run.stderr);
    assert_eq!(
        land_line(&run),
        "land: base=not-pushed(non-fast-forward) branch=pushed remote-branch=kept(base-not-pushed)"
    );
}

#[test]
fn should_push_nothing_and_exit_3_when_several_remotes_have_no_push_default() {
    let sandbox = sandbox();
    let first = sandbox.connect();
    let second = sandbox.add_remote("second");
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    let first_before = first.branch_commit(&sandbox.main_branch());

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 3, "{}", run.stderr);
    assert_eq!(
        land_line(&run),
        "land: base=not-pushed(ambiguous-remote) branch=not-pushed(ambiguous-remote) remote-branch=kept(base-not-pushed)"
    );
    assert!(
        run.stderr.contains("git config remote.pushDefault <name>"),
        "{}",
        run.stderr
    );
    assert_eq!(first.branch_commit(&sandbox.main_branch()), first_before);
    assert_eq!(second.branch_commit(&sandbox.main_branch()), "");
}

#[test]
fn should_push_to_the_push_default_when_several_remotes_exist() {
    let sandbox = sandbox();
    let first = sandbox.connect();
    let second = sandbox.add_remote("second");
    git_run(
        &sandbox.main_path(),
        &["config", "remote.pushDefault", "second"],
    );
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    let first_before = first.branch_commit(&sandbox.main_branch());

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        second.branch_commit(&sandbox.main_branch()),
        git_output(&worktree, &["rev-parse", "HEAD"])
    );
    assert_eq!(first.branch_commit(&sandbox.main_branch()), first_before);
}

#[test]
fn should_push_nothing_when_land_push_is_false() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    sandbox.write_local_config("[land]\npush = false\n");
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    let base_before = remote.branch_commit(&sandbox.main_branch());

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        land_line(&run),
        "land: base=disabled branch=disabled remote-branch=kept(disabled)"
    );
    assert_eq!(remote.branch_commit(&sandbox.main_branch()), base_before);
    assert_eq!(remote.branch_commit(FEATURE), "");
}

#[test]
fn should_ignore_a_land_push_key_added_by_the_branch_being_landed() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "devslot.toml", "[land]\npush = false\n");

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(
        land_line(&run).starts_with("land: base=pushed "),
        "{}",
        run.stdout
    );
    assert_eq!(
        remote.branch_commit(&sandbox.main_branch()),
        git_output(&worktree, &["rev-parse", "HEAD"])
    );
}

#[test]
fn should_keep_the_remote_branch_when_it_is_not_named_like_the_worktree_folder() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    git_run(&worktree, &["branch", "-m", "renamed"]);
    commit_file(&worktree, "one.txt", "1\n");
    push_branch_to(&worktree, "origin", "renamed");

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        land_line(&run),
        "land: base=pushed branch=not-needed remote-branch=kept(not-named-like-worktree)"
    );
    assert_ne!(remote.branch_commit("renamed"), "");
}

#[test]
fn should_print_a_parsable_land_line_without_git_text_when_the_remote_is_unreachable() {
    let sandbox = sandbox();
    sandbox.connect();
    let missing = sandbox.root.path().join("missing-remote.git");
    git_run(
        &sandbox.main_path(),
        &[
            "remote",
            "set-url",
            "origin",
            &missing.display().to_string(),
        ],
    );
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 3, "{}", run.stderr);
    assert_eq!(
        run.stdout.lines().last().unwrap(),
        "land: base=not-pushed(network) branch=not-pushed(network) remote-branch=kept(base-not-pushed)"
    );
    assert!(!run.stdout.contains("missing-remote"), "{}", run.stdout);
    assert!(!run.stderr.contains("missing-remote"), "{}", run.stderr);
}

#[test]
fn should_announce_the_commits_of_the_base_pushed_with_the_branch() {
    let sandbox = sandbox();
    let _remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    commit_file(&sandbox.main_path(), "main-only.txt", "main\n");
    let base = sandbox.main_branch();
    git_run(&worktree, &["rebase", "-q", &base]);

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(
        run.stdout.contains("(1 commit of ")
            && run.stdout.contains("outside this branch pushed too)"),
        "{}",
        run.stdout
    );
}

#[test]
fn should_keep_a_same_named_remote_branch_that_only_lags_behind_the_base() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created("staging");
    push_branch_to(&worktree, "origin", "staging");
    let lagging = remote.branch_commit("staging");
    commit_file(&worktree, "one.txt", "1\n");

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        land_line(&run),
        "land: base=pushed branch=not-needed remote-branch=kept(not-merged)"
    );
    assert_eq!(remote.branch_commit("staging"), lagging);
}

#[test]
fn should_delete_the_remote_branch_when_it_was_pushed_before_a_rebase() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    push_branch_to(&worktree, "origin", FEATURE);
    commit_file(&sandbox.main_path(), "base.txt", "b\n");
    git_run(&worktree, &["rebase", &sandbox.main_branch()]);

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        land_line(&run),
        "land: base=pushed branch=not-needed remote-branch=deleted"
    );
    assert_eq!(remote.branch_commit(FEATURE), "");
}

#[test]
fn should_keep_the_remote_branch_when_it_has_a_commit_the_rebased_branch_lacks() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    let reviewed = git_output(&worktree, &["rev-parse", "HEAD"]);
    commit_file(&worktree, "extra.txt", "x\n");
    push_branch_to(&worktree, "origin", FEATURE);
    let extra = remote.branch_commit(FEATURE);
    git_run(&worktree, &["reset", "--hard", &reviewed]);
    commit_file(&sandbox.main_path(), "base.txt", "b\n");
    git_run(&worktree, &["rebase", &sandbox.main_branch()]);

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        land_line(&run),
        "land: base=pushed branch=not-needed remote-branch=kept(not-merged)"
    );
    assert_eq!(remote.branch_commit(FEATURE), extra);
}

#[test]
fn should_push_to_the_upstream_remote_when_several_remotes_exist_and_the_base_tracks_one() {
    let sandbox = sandbox();
    let first = sandbox.connect();
    let second = sandbox.add_remote("second");
    let branch = sandbox.main_branch();
    git_run(
        &sandbox.main_path(),
        &["push", "-q", "-u", "origin", &branch],
    );
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    let second_before = second.branch_commit(&branch);

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        first.branch_commit(&branch),
        git_output(&worktree, &["rev-parse", "HEAD"])
    );
    assert_eq!(second.branch_commit(&branch), second_before);
}

/// The hook of a remote that refuses the base, then a landing that exits 3.
fn land_refused_by_the_remote(sandbox: &Sandbox, remote: &Remote, worktree: &Path) {
    remote.install_hook(
        "pre-receive",
        &format!(
            "#!/bin/sh\nwhile read old new ref; do\n  [ \"$ref\" = refs/heads/{} ] && exit 1\ndone\nexit 0\n",
            sandbox.main_branch()
        ),
    );
    let run = sandbox.land_with_remote(worktree);
    assert_eq!(run.status, 3, "{}", run.stderr);
    std::fs::remove_file(remote.path().join("hooks/pre-receive")).unwrap();
}

/// A published branch whose first landing was refused by the remote.
fn refused_landing() -> (Sandbox, Remote, PathBuf) {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    land_refused_by_the_remote(&sandbox, &remote, &worktree);
    (sandbox, remote, worktree)
}

fn remembered_landing(sandbox: &Sandbox) -> String {
    let key = format!("branch.{FEATURE}.devslotLanding");
    git_output(&sandbox.main_path(), &["config", "--get", &key])
}

#[test]
fn should_delete_the_remote_branch_when_the_land_is_run_again_after_exit_3() {
    let (sandbox, remote, worktree) = refused_landing();
    assert_ne!(remembered_landing(&sandbox), "");

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        land_line(&run),
        "land: base=pushed branch=not-needed remote-branch=deleted"
    );
    assert_eq!(remote.branch_commit(FEATURE), "");
    assert_eq!(remembered_landing(&sandbox), "");
}

#[test]
fn should_delete_the_remote_branch_when_the_base_was_pushed_by_hand_after_exit_3() {
    let (sandbox, remote, worktree) = refused_landing();
    git_run(
        &sandbox.main_path(),
        &["push", "-q", "origin", &sandbox.main_branch()],
    );

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(
        land_line(&run).ends_with("remote-branch=deleted"),
        "{}",
        run.stdout
    );
    assert_eq!(remote.branch_commit(FEATURE), "");
}

#[test]
fn should_delete_the_remote_branch_when_commits_were_added_after_exit_3() {
    let (sandbox, remote, worktree) = refused_landing();
    commit_file(&worktree, "two.txt", "2\n");

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(
        land_line(&run).ends_with("remote-branch=deleted"),
        "{}",
        run.stdout
    );
    assert_eq!(remote.branch_commit(FEATURE), "");
}

#[test]
fn should_keep_the_remote_branch_when_someone_added_a_commit_to_it_after_exit_3() {
    let (sandbox, remote, worktree) = refused_landing();
    let landed = git_output(&worktree, &["rev-parse", "HEAD"]);
    commit_file(&worktree, "theirs.txt", "theirs\n");
    push_branch_to(&worktree, "origin", FEATURE);
    let theirs = remote.branch_commit(FEATURE);
    git_run(&worktree, &["reset", "-q", "--hard", &landed]);

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(
        land_line(&run),
        "land: base=pushed branch=not-needed remote-branch=kept(not-merged)"
    );
    assert_eq!(remote.branch_commit(FEATURE), theirs);
}

#[test]
fn should_keep_the_remote_branch_when_another_branch_took_it_as_base_after_exit_3() {
    let (sandbox, remote, worktree) = refused_landing();
    git_run(
        &sandbox.main_path(),
        &["config", "branch.other.devslotBase", FEATURE],
    );
    git_run(&sandbox.main_path(), &["branch", "other"]);

    let run = sandbox.land_with_remote(&worktree);

    assert!(
        land_line(&run).ends_with("remote-branch=kept(in-use)"),
        "{}",
        run.stdout
    );
    assert_ne!(remote.branch_commit(FEATURE), "");
}

#[test]
fn should_keep_a_remote_branch_merely_behind_the_base_when_the_land_is_run_again() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    push_branch_to(&sandbox.main_path(), "origin", FEATURE);
    let behind = remote.branch_commit(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    remote.install_hook("pre-receive", "#!/bin/sh\nexit 1\n");
    assert_eq!(sandbox.land_with_remote(&worktree).status, 3);
    std::fs::remove_file(remote.path().join("hooks/pre-receive")).unwrap();

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(
        land_line(&run),
        "land: base=pushed branch=not-needed remote-branch=kept(not-merged)"
    );
    assert_eq!(remote.branch_commit(FEATURE), behind);
}

#[test]
fn should_ignore_the_remembered_landing_when_its_commit_left_the_branch() {
    let (sandbox, remote, worktree) = refused_landing();
    git_run(&sandbox.main_path(), &["reset", "-q", "--hard", "HEAD~1"]);
    commit_file(&sandbox.main_path(), "moved.txt", "moved\n");
    let base = sandbox.main_branch();
    git_run(&sandbox.main_path(), &["push", "-q", "origin", &base]);
    git_run(&worktree, &["reset", "-q", "--hard", &base]);
    git_run(&worktree, &["push", "-q", "-f", "origin", FEATURE]);
    let behind = remote.branch_commit(FEATURE);
    commit_file(&worktree, "two.txt", "2\n");

    let run = sandbox.land_with_remote(&worktree);

    assert!(
        land_line(&run).ends_with("remote-branch=kept(not-merged)"),
        "{}",
        run.stdout
    );
    assert_eq!(remote.branch_commit(FEATURE), behind);
}

#[test]
fn should_keep_the_remote_branch_when_the_land_is_run_again_onto_another_target() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let main_path = sandbox.main_path();
    let main_branch = sandbox.main_branch();
    git_run(&main_path, &["branch", "lot/x"]);
    commit_file(&main_path, "lagging.txt", "1\n");
    push_branch_to(&main_path, "origin", FEATURE);
    commit_file(&main_path, "newer.txt", "2\n");
    let lagging = remote.branch_commit(FEATURE);
    let worktree = sandbox.added(&[FEATURE, "--from", &main_branch, "--base", "lot/x"]);
    commit_file(&worktree, "one.txt", "1\n");
    remote.install_hook("pre-receive", "#!/bin/sh\nexit 1\n");
    assert_eq!(sandbox.land_with_remote(&worktree).status, 3);
    std::fs::remove_file(remote.path().join("hooks/pre-receive")).unwrap();
    git_run(&main_path, &["merge", "-q", "--ff-only", "lot/x"]);

    let run = sandbox.land_in(&worktree, &["--onto", &main_branch]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(remote.branch_commit(FEATURE), lagging);
}

#[test]
fn should_keep_a_lagging_remote_branch_when_the_land_is_run_again_after_a_merge() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let main_path = sandbox.main_path();
    let main_branch = sandbox.main_branch();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    let colleague = tempfile::tempdir().unwrap();
    let url = remote.path().display().to_string();
    git_run(
        colleague.path(),
        &["clone", "-q", "-b", &main_branch, &url, "."],
    );
    commit_file(colleague.path(), "lagging.txt", "1\n");
    push_branch_to(colleague.path(), "origin", FEATURE);
    commit_file(colleague.path(), "newer.txt", "2\n");
    push_branch_to(colleague.path(), "origin", &main_branch);
    let lagging = remote.branch_commit(FEATURE);
    assert_eq!(sandbox.land_with_remote(&worktree).status, 3);
    git_run(&main_path, &["fetch", "-q", "origin"]);
    let tracking = format!("origin/{main_branch}");
    git_run(&worktree, &["merge", "-q", "--no-edit", &tracking]);

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(remote.branch_commit(FEATURE), lagging);
}

#[test]
fn should_keep_a_lagging_remote_branch_when_the_land_is_run_again_after_a_failed_deletion() {
    let sandbox = sandbox();
    let remote = sandbox.connect();
    let main_path = sandbox.main_path();
    let main_branch = sandbox.main_branch();
    let colleague = tempfile::tempdir().unwrap();
    let url = remote.path().display().to_string();
    git_run(
        colleague.path(),
        &["clone", "-q", "-b", &main_branch, &url, "."],
    );
    commit_file(colleague.path(), "lagging.txt", "1\n");
    push_branch_to(colleague.path(), "origin", FEATURE);
    commit_file(colleague.path(), "newer.txt", "2\n");
    push_branch_to(colleague.path(), "origin", &main_branch);
    let lagging = remote.branch_commit(FEATURE);
    git_run(&main_path, &["fetch", "-q", "origin"]);
    let start = format!("origin/{main_branch}");
    let worktree = sandbox.added(&[FEATURE, "--from", &start]);
    commit_file(&worktree, "one.txt", "1\n");
    git_run(&main_path, &["config", "remote.origin.uploadpack", "false"]);
    let first = sandbox.land_with_remote(&worktree);
    assert!(
        land_line(&first).contains("base=pushed") && land_line(&first).contains("kept("),
        "{}",
        first.stdout
    );
    git_run(
        &main_path,
        &["config", "--unset", "remote.origin.uploadpack"],
    );

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(remote.branch_commit(FEATURE), lagging);
}

/// Puts the worktrees root in a folder of its own, so that `ds ls` walks
/// nothing else than it.
fn isolate_worktrees_root(sandbox: &Sandbox) {
    let root = sandbox.root.path().join("dev/.worktrees");
    std::fs::create_dir_all(&root).unwrap();
    sandbox.main.machine().write_global_config(&format!(
        "{}[worktrees]\nroot = \"{}\"\n",
        support::TEST_SLOTS,
        root.display()
    ));
}

fn listed_project(sandbox: &Sandbox) -> serde_json::Value {
    let run = sandbox.main.run_in(&sandbox.main_path(), &["ls", "--json"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    let listing: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
    let path = sandbox.main_path().display().to_string();
    listing["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|project| project["path"] == path.as_str())
        .unwrap_or_else(|| panic!("no project at {path}: {listing:#}"))
        .clone()
}

#[test]
fn should_list_the_last_landing_and_why_the_remote_branch_was_kept() {
    let sandbox = sandbox();
    isolate_worktrees_root(&sandbox);
    let _remote = sandbox.connect();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    push_branch_to(&worktree, "origin", FEATURE);
    git_run(
        &sandbox.main_path(),
        &["config", "branch.child.devslotBase", FEATURE],
    );
    assert_eq!(
        listed_project(&sandbox)["last_landing"],
        serde_json::Value::Null
    );

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    let project = listed_project(&sandbox);
    let landing = &project["last_landing"];
    assert_eq!(landing["branch"], FEATURE);
    assert_eq!(landing["target"], sandbox.main_branch().as_str());
    assert_eq!(landing["base"], "pushed");
    assert_eq!(landing["remote_branch"], "kept(in-use)");
    let worktree_path = worktree.canonicalize().unwrap().display().to_string();
    assert!(
        project["checkouts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|checkout| checkout["kind"] == "worktree"
                && checkout["path"] == worktree_path.as_str()
                && checkout["branch"] == FEATURE),
        "{project:#}"
    );
}

#[test]
fn should_land_and_warn_when_the_landing_cannot_be_recorded() {
    let sandbox = sandbox();
    let worktree = sandbox.created(FEATURE);
    commit_file(&worktree, "one.txt", "1\n");
    let landed = sandbox
        .main
        .machine()
        .state_directory()
        .join("worktrees/landed");
    std::fs::create_dir_all(landed.parent().unwrap()).unwrap();
    std::fs::write(&landed, "in the way").unwrap();

    let run = sandbox.land_with_remote(&worktree);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stderr.contains("could not record"), "{}", run.stderr);
}
