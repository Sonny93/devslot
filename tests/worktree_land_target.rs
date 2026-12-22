#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `ds worktree land` onto a branch the main checkout does not have: checked
//! out nowhere, or in another worktree.

mod support;

use std::path::{Path, PathBuf};
use std::process::Stdio;

use support::Run;
use support::sandbox::{Sandbox, commit_file, git_command, git_output, git_run, sandbox};

const LOT: &str = "lot/x";
const LOCAL_NOTE: &str = "my own notes\n";

/// A sandbox with a branch `lot/x` checked out nowhere, a worktree with one
/// commit whose base is that branch, and an untracked file in the main
/// checkout.
fn sandbox_on_lot() -> (Sandbox, PathBuf) {
    let sandbox = sandbox();
    git_run(&sandbox.main_path(), &["branch", LOT]);
    let worktree = sandbox.added(&["feature", "--from", LOT]);
    commit_file(&worktree, "one.txt", "1\n");
    std::fs::write(sandbox.main_path().join("notes.txt"), LOCAL_NOTE).unwrap();
    (sandbox, worktree)
}

/// A second worktree of the repository, with `lot/x` checked out.
fn check_out_lot(sandbox: &Sandbox) -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().canonicalize().unwrap().join("lot");
    let text = path.display().to_string();
    git_run(&sandbox.main_path(), &["worktree", "add", "-q", &text, LOT]);
    (folder, path)
}

fn connect(sandbox: &Sandbox) -> tempfile::TempDir {
    let remote = tempfile::tempdir().unwrap();
    git_run(remote.path(), &["init", "-q", "--bare"]);
    let path = remote.path().display().to_string();
    git_run(&sandbox.main_path(), &["remote", "add", "origin", &path]);
    let main_branch = sandbox.main_branch();
    git_run(
        &sandbox.main_path(),
        &["push", "-q", "origin", &main_branch, LOT],
    );
    remote
}

fn head(directory: &Path) -> String {
    git_output(directory, &["rev-parse", "HEAD"])
}

/// What the main checkout has: its commit, its branch and its files.
fn main_state(sandbox: &Sandbox) -> (String, String, String) {
    let main = sandbox.main_path();
    (
        head(&main),
        sandbox.main_branch(),
        git_output(&main, &["status", "--porcelain"]),
    )
}

fn assert_refused(run: &Run, message: &str) {
    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains(message), "{}", run.stderr);
    assert_eq!(run.stdout, "");
}

#[test]
fn should_move_only_the_branch_when_it_is_checked_out_nowhere() {
    let (sandbox, worktree) = sandbox_on_lot();
    let before = main_state(&sandbox);

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stdout.contains("lot/x moved from"), "{}", run.stdout);
    assert_eq!(sandbox.commit_of(LOT), head(&worktree));
    assert_eq!(main_state(&sandbox), before);
    assert!(!sandbox.main_path().join("one.txt").exists());
    assert!(!sandbox.main_path().join(".git/FETCH_HEAD").exists());
}

#[test]
fn should_push_the_branch_when_it_is_checked_out_nowhere() {
    let (sandbox, worktree) = sandbox_on_lot();
    let remote = connect(&sandbox);

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stdout.contains("land: base=pushed"), "{}", run.stdout);
    assert_eq!(
        git_output(remote.path(), &["rev-parse", LOT]),
        head(&worktree)
    );
}

#[test]
fn should_advance_the_base_without_touching_the_main_checkout_when_it_is_on_another_branch() {
    let sandbox = sandbox();
    let worktree = sandbox.created("feature");
    commit_file(&worktree, "one.txt", "1\n");
    let base = sandbox.main_branch();
    git_run(&sandbox.main_path(), &["checkout", "-q", "-b", "other"]);
    let before = main_state(&sandbox);

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(sandbox.commit_of(&base), head(&worktree));
    assert_eq!(main_state(&sandbox), before);
}

#[test]
fn should_advance_the_base_when_the_main_checkout_is_detached() {
    let sandbox = sandbox();
    let worktree = sandbox.created("feature");
    commit_file(&worktree, "one.txt", "1\n");
    let base = sandbox.main_branch();
    git_run(&sandbox.main_path(), &["checkout", "-q", "--detach"]);
    let before = head(&sandbox.main_path());

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(sandbox.commit_of(&base), head(&worktree));
    assert_eq!(head(&sandbox.main_path()), before);
}

#[test]
fn should_advance_the_other_worktree_with_its_files_when_it_is_clean() {
    let (sandbox, worktree) = sandbox_on_lot();
    let (_folder, lot) = check_out_lot(&sandbox);
    let before = main_state(&sandbox);

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(head(&lot), head(&worktree));
    assert!(lot.join("one.txt").exists());
    assert_eq!(git_output(&lot, &["status", "--porcelain"]), "");
    assert_eq!(main_state(&sandbox), before);
}

#[test]
fn should_refuse_when_the_other_worktree_has_modified_files() {
    let (sandbox, worktree) = sandbox_on_lot();
    let (_folder, lot) = check_out_lot(&sandbox);
    std::fs::write(lot.join(".gitignore"), "edited\n").unwrap();
    let before = sandbox.commit_of(LOT);

    let run = sandbox.land_in(&worktree, &[]);

    assert_refused(&run, "uncommitted change(s) to tracked files");
    assert_eq!(sandbox.commit_of(LOT), before);
    assert_eq!(
        std::fs::read_to_string(lot.join(".gitignore")).unwrap(),
        "edited\n"
    );
}

#[test]
fn should_refuse_when_the_other_worktree_has_a_merge_in_progress() {
    let (sandbox, worktree) = sandbox_on_lot();
    let (_folder, lot) = check_out_lot(&sandbox);
    let merge_head = git_output(&lot, &["rev-parse", "--git-path", "MERGE_HEAD"]);
    std::fs::write(lot.join(merge_head), format!("{}\n", head(&lot))).unwrap();
    let before = sandbox.commit_of(LOT);

    let run = sandbox.land_in(&worktree, &[]);

    assert_refused(&run, "a merge is in progress in the worktree");
    assert_eq!(sandbox.commit_of(LOT), before);
}

#[test]
fn should_refuse_and_keep_the_file_when_the_other_worktree_would_lose_it() {
    let (sandbox, worktree) = sandbox_on_lot();
    let (_folder, lot) = check_out_lot(&sandbox);
    std::fs::write(lot.join("one.txt"), "mine\n").unwrap();

    let run = sandbox.land_in(&worktree, &[]);

    assert_refused(&run, "the landing would overwrite one.txt in the worktree");
    assert_eq!(
        std::fs::read_to_string(lot.join("one.txt")).unwrap(),
        "mine\n"
    );
}

#[test]
fn should_refuse_when_the_folder_of_the_other_worktree_is_gone() {
    let (sandbox, worktree) = sandbox_on_lot();
    let (_folder, lot) = check_out_lot(&sandbox);
    std::fs::remove_dir_all(&lot).unwrap();
    let before = sandbox.commit_of(LOT);

    let run = sandbox.land_in(&worktree, &[]);

    assert_refused(&run, "which is missing");
    assert_eq!(sandbox.commit_of(LOT), before);
}

#[test]
fn should_refuse_when_the_target_is_being_rebased() {
    let (sandbox, worktree) = sandbox_on_lot();
    let (_folder, lot) = check_out_lot(&sandbox);
    commit_file(&lot, "lot.txt", "lot\n");
    let rebase = git_command(&lot, &["rebase", "--exec", "false", "HEAD~1"])
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(!rebase.success());
    git_run(&worktree, &["rebase", "-q", LOT]);
    let before = sandbox.commit_of(LOT);

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("git refused"), "{}", run.stderr);
    assert_eq!(sandbox.commit_of(LOT), before);
}

#[test]
fn should_refuse_when_the_base_moved_on_a_branch_checked_out_nowhere() {
    let (sandbox, worktree) = sandbox_on_lot();
    let other = sandbox.added(&["other", "--from", LOT]);
    commit_file(&other, "other.txt", "other\n");
    assert_eq!(sandbox.land_in(&other, &[]).status, 0);
    let before = sandbox.commit_of(LOT);

    let run = sandbox.land_in(&worktree, &[]);

    assert_refused(&run, "the base moved");
    assert_eq!(sandbox.commit_of(LOT), before);
}

#[test]
fn should_refuse_the_target_when_it_is_not_a_branch_of_its_own() {
    let (sandbox, worktree) = sandbox_on_lot();
    let main_branch = sandbox.main_branch();
    git_run(
        &sandbox.main_path(),
        &[
            "symbolic-ref",
            "refs/heads/alias",
            &format!("refs/heads/{main_branch}"),
        ],
    );
    let cases = [
        ("missing", "is not a local branch"),
        ("lot/x:refs/heads/other", "is not a local branch"),
        ("--upload-pack=true", "is not a local branch"),
        ("feature", "is the branch of this worktree"),
        ("alias", "is an alias of another branch"),
    ];

    for (target, message) in cases {
        let onto = format!("--onto={target}");
        let run = sandbox.land_in(&worktree, &[&onto]);

        assert_refused(&run, message);
    }
}

#[test]
fn should_not_push_when_the_target_commits_push_disabled() {
    let (sandbox, _) = sandbox_on_lot();
    let remote = connect(&sandbox);
    let main = sandbox.main_path();
    git_run(&main, &["checkout", "-q", "-b", "quiet"]);
    let config = "[land]\npush = false\n";
    commit_file(&main, "devslot.toml", config);
    git_run(&main, &["checkout", "-q", "-"]);
    let worktree = sandbox.added(&["silent", "--from", "quiet"]);
    commit_file(&worktree, "two.txt", "2\n");

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stdout.contains("land: base=disabled"), "{}", run.stdout);
    assert_eq!(sandbox.commit_of("quiet"), head(&worktree));
    assert_eq!(
        git_output(remote.path(), &["rev-parse", "--verify", "-q", "quiet"]),
        ""
    );
}

#[test]
fn should_refuse_the_second_land_until_it_is_rebased_when_two_run_at_once() {
    let (sandbox, worktree) = sandbox_on_lot();
    let remote = connect(&sandbox);
    let other = sandbox.added(&["other", "--from", LOT]);
    commit_file(&other, "other.txt", "other\n");
    let hook = remote.path().join("hooks/pre-receive");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    support::install_executable(&hook, "#!/bin/sh\nsleep 1\n");

    let (first, second) = std::thread::scope(|scope| {
        let first = scope.spawn(|| sandbox.land_in(&worktree, &[]));
        let second = scope.spawn(|| sandbox.land_in(&other, &[]));
        (first.join().unwrap(), second.join().unwrap())
    });

    let (passed, refused, late) = if first.status == 0 {
        (first, second, &other)
    } else {
        (second, first, &worktree)
    };
    assert_eq!(passed.status, 0, "{}", passed.stderr);
    assert_refused(&refused, "the base moved");
    git_run(late, &["rebase", "-q", LOT]);
    let again = sandbox.land_in(late, &[]);
    assert_eq!(again.status, 0, "{}", again.stderr);
    assert_eq!(sandbox.commit_of(LOT), head(late));
}

#[test]
fn should_refuse_to_push_when_the_target_did_not_receive_the_commit() {
    let (sandbox, worktree) = sandbox_on_lot();
    let remote = connect(&sandbox);
    let (_folder, lot) = check_out_lot(&sandbox);
    let before = sandbox.commit_of(LOT);
    let hook = sandbox.main_path().join(".git/hooks/post-merge");
    support::install_executable(&hook, "#!/bin/sh\ngit reset -q --hard HEAD~1\n");

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains("did not receive"), "{}", run.stderr);
    assert_eq!(head(&lot), before);
    assert_eq!(git_output(remote.path(), &["rev-parse", LOT]), before);
}

#[test]
fn should_keep_a_remote_branch_that_only_lags_behind_when_the_local_base_is_stale() {
    let (sandbox, worktree) = sandbox_on_lot();
    let remote = connect(&sandbox);
    let stale = sandbox.commit_of(LOT);
    commit_file(&worktree, "colleague.txt", "1\n");
    let lagging = head(&worktree);
    let feature = format!("{lagging}:refs/heads/feature");
    git_run(&worktree, &["push", "-q", "origin", &feature]);
    commit_file(&worktree, "upstream.txt", "2\n");
    let upstream = format!("HEAD:refs/heads/{LOT}");
    git_run(&worktree, &["push", "-q", "origin", &upstream]);
    assert_eq!(sandbox.commit_of(LOT), stale);
    commit_file(&worktree, "work.txt", "3\n");

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        git_output(remote.path(), &["rev-parse", "feature"]),
        lagging
    );
}

#[test]
fn should_keep_a_remote_branch_that_only_lags_behind_when_the_local_base_has_diverged() {
    let (sandbox, worktree) = sandbox_on_lot();
    let remote = connect(&sandbox);
    let (_folder, lot) = check_out_lot(&sandbox);
    commit_file(&lot, "unpushed.txt", "0\n");
    git_run(&worktree, &["rebase", "-q", LOT]);
    let colleague = tempfile::tempdir().unwrap();
    let url = remote.path().display().to_string();
    git_run(colleague.path(), &["clone", "-q", "-b", LOT, &url, "."]);
    commit_file(colleague.path(), "lagging.txt", "1\n");
    git_run(
        colleague.path(),
        &["push", "-q", "origin", "HEAD:refs/heads/feature"],
    );
    commit_file(colleague.path(), "newer.txt", "2\n");
    let upstream = format!("HEAD:refs/heads/{LOT}");
    git_run(colleague.path(), &["push", "-q", "origin", &upstream]);
    let lagging = git_output(remote.path(), &["rev-parse", "feature"]);
    git_run(&sandbox.main_path(), &["fetch", "-q", "origin"]);
    let tracking = format!("origin/{LOT}");
    git_run(&worktree, &["merge", "-q", "--no-edit", &tracking]);

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        git_output(remote.path(), &["rev-parse", "feature"]),
        lagging
    );
}

#[test]
fn should_publish_the_landing_when_git_dies_after_moving_the_base() {
    let (sandbox, worktree) = sandbox_on_lot();
    let remote = connect(&sandbox);
    let (_folder, lot) = check_out_lot(&sandbox);
    let hook = sandbox.main_path().join(".git/hooks/post-merge");
    support::install_executable(&hook, "#!/bin/sh\nkill -KILL $PPID\n");

    let run = sandbox.land_in(&worktree, &[]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stderr.contains("received the branch"), "{}", run.stderr);
    assert_eq!(head(&lot), head(&worktree));
    assert_eq!(
        git_output(remote.path(), &["rev-parse", LOT]),
        head(&worktree)
    );
}
