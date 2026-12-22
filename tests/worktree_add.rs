#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `ds worktree add` end to end: real git in temp folders and a pretend machine.

mod support;

use std::path::Path;

use support::Run;
use support::sandbox::{Sandbox, commit_file, git_command, git_output, git_run, sandbox};

const LOT: &str = "lot/x";

/// A sandbox whose main checkout stays on its branch while `lot/x` is one
/// commit ahead of it.
fn sandbox_with_lot() -> (Sandbox, String) {
    let sandbox = sandbox();
    let main = sandbox.main_path();
    let branch = sandbox.main_branch();
    git_run(&main, &["checkout", "-q", "-b", LOT]);
    commit_file(&main, "lot.txt", "lot\n");
    git_run(&main, &["checkout", "-q", &branch]);
    (sandbox, branch)
}

/// Makes `origin/lot/x` exist, one commit ahead of the local `lot/x`.
fn fetched_lot(sandbox: &Sandbox) {
    let main = sandbox.main_path();
    let local = sandbox.commit_of(LOT);
    git_run(&main, &["remote", "add", "origin", "/nonexistent"]);
    let branch = sandbox.main_branch();
    git_run(&main, &["checkout", "-q", LOT]);
    commit_file(&main, "remote.txt", "remote\n");
    git_run(&main, &["update-ref", "refs/remotes/origin/lot/x", "HEAD"]);
    git_run(&main, &["reset", "-q", "--hard", &local]);
    git_run(&main, &["checkout", "-q", &branch]);
}

fn has_base(sandbox: &Sandbox, branch: &str) -> bool {
    !sandbox.recorded_base(branch).is_empty()
}

fn has_branch(sandbox: &Sandbox, branch: &str) -> bool {
    !sandbox
        .commit_of(&format!("refs/heads/{branch}"))
        .is_empty()
}

fn assert_refused(run: &Run, message: &str) {
    assert_eq!(run.status, 1, "{}", run.stderr);
    assert!(run.stderr.contains(message), "{}", run.stderr);
    assert_eq!(run.stdout, "");
}

fn head(worktree: &Path) -> String {
    git_output(worktree, &["rev-parse", "HEAD"])
}

#[test]
fn should_start_from_the_branch_and_record_it_when_it_is_local() {
    let (sandbox, _) = sandbox_with_lot();

    let run = sandbox.add(&["feature", "--from", LOT]);

    let worktree = sandbox
        .root
        .path()
        .canonicalize()
        .unwrap()
        .join(sandbox.main_path().file_name().unwrap())
        .join("feature");
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, format!("{}\n", worktree.display()));
    assert_eq!(head(&worktree), sandbox.commit_of(LOT));
    assert_eq!(
        git_output(&worktree, &["symbolic-ref", "--short", "HEAD"]),
        "feature"
    );
    assert_eq!(sandbox.recorded_base("feature"), LOT);
}

#[test]
fn should_set_no_upstream_when_git_is_set_to_always_track() {
    let (sandbox, _) = sandbox_with_lot();
    git_run(
        &sandbox.main_path(),
        &["config", "branch.autoSetupMerge", "always"],
    );

    sandbox.added(&["feature", "--from", LOT]);

    assert_eq!(
        git_output(
            &sandbox.main_path(),
            &["config", "--get", "branch.feature.merge"]
        ),
        ""
    );
}

#[test]
fn should_record_the_local_branch_when_starting_from_a_remote_branch() {
    let (sandbox, _) = sandbox_with_lot();
    fetched_lot(&sandbox);

    let worktree = sandbox.added(&["feature", "--from", "origin/lot/x"]);

    assert_eq!(head(&worktree), sandbox.commit_of("origin/lot/x"));
    assert_eq!(sandbox.recorded_base("feature"), LOT);
}

#[test]
fn should_record_nothing_and_say_so_when_the_remote_branch_has_no_local_branch() {
    let (sandbox, _) = sandbox_with_lot();
    fetched_lot(&sandbox);
    git_run(&sandbox.main_path(), &["branch", "-q", "-D", LOT]);

    let run = sandbox.add(&["feature", "--from", "origin/lot/x"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(
        run.stderr.contains("nothing is recorded as the base"),
        "{}",
        run.stderr
    );
    assert!(!has_base(&sandbox, "feature"));
}

#[test]
fn should_warn_when_an_existing_branch_without_a_base_lacks_the_asked_start() {
    let (sandbox, _) = sandbox_with_lot();
    fetched_lot(&sandbox);
    git_run(&sandbox.main_path(), &["branch", "-q", "-D", LOT]);
    git_run(&sandbox.main_path(), &["branch", "feature"]);

    let run = sandbox.add(&["feature", "--from", "origin/lot/x"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stderr.contains("does not contain"), "{}", run.stderr);
}

#[test]
fn should_record_the_given_base_when_it_differs_from_the_start() {
    let (sandbox, branch) = sandbox_with_lot();

    let worktree = sandbox.added(&["feature", "--from", LOT, "--base", &branch]);

    assert_eq!(head(&worktree), sandbox.commit_of(LOT));
    assert_eq!(sandbox.recorded_base("feature"), branch);
}

#[test]
fn should_record_the_branch_of_the_main_checkout_when_no_start_is_given() {
    let (sandbox, branch) = sandbox_with_lot();

    let worktree = sandbox.added(&["feature"]);

    assert_eq!(head(&worktree), sandbox.commit_of(&branch));
    assert_eq!(sandbox.recorded_base("feature"), branch);
}

#[test]
fn should_give_the_same_worktree_and_move_nothing_when_run_again() {
    let (sandbox, _) = sandbox_with_lot();
    let worktree = sandbox.added(&["feature", "--from", LOT]);
    commit_file(&worktree, "one.txt", "1\n");
    let before = head(&worktree);

    let again = sandbox.added(&["feature", "--from", LOT]);

    assert_eq!(again, worktree);
    assert_eq!(head(&worktree), before);
}

#[test]
fn should_refuse_and_change_nothing_when_run_again_with_another_base() {
    let (sandbox, branch) = sandbox_with_lot();
    let worktree = sandbox.added(&["feature", "--from", LOT]);
    let before = head(&worktree);

    let run = sandbox.add(&["feature", "--from", &branch]);

    assert_refused(&run, "already exists with the base lot/x");
    assert_eq!(head(&worktree), before);
    assert_eq!(sandbox.recorded_base("feature"), LOT);
}

#[test]
fn should_refuse_an_existing_branch_when_it_has_its_own_commits_and_no_base() {
    let (sandbox, _) = sandbox_with_lot();
    let main = sandbox.main_path();
    let branch = sandbox.main_branch();
    git_run(&main, &["checkout", "-q", "-b", "feature"]);
    commit_file(&main, "own.txt", "own\n");
    git_run(&main, &["checkout", "-q", &branch]);

    let run = sandbox.add(&["feature", "--from", LOT]);

    assert_refused(&run, "already exists with no base");
    assert!(!has_base(&sandbox, "feature"));
}

#[test]
fn should_refuse_when_the_worktree_was_switched_to_another_branch() {
    let (sandbox, _) = sandbox_with_lot();
    let worktree = sandbox.added(&["feature", "--from", LOT]);
    git_run(&worktree, &["checkout", "-q", "-b", "elsewhere"]);

    let run = sandbox.add(&["feature", "--from", LOT]);

    assert_refused(&run, "is not on the branch feature");
}

#[test]
fn should_refuse_the_name_when_it_is_not_a_safe_branch_name() {
    let (sandbox, _) = sandbox_with_lot();

    for name in ["-x", "a/b", "..", "feature.lock", "a b"] {
        let run = sandbox.add(&["--", name]);

        assert_eq!(run.status, 2, "{name}: {}", run.stderr);
        assert_eq!(run.stdout, "", "{name}");
    }
}

#[test]
fn should_refuse_the_start_when_it_is_not_a_branch() {
    let (sandbox, _) = sandbox_with_lot();
    git_run(&sandbox.main_path(), &["tag", "v1"]);
    let commit = sandbox.commit_of(LOT);

    for start in ["v1", commit.as_str(), "missing", "origin/missing", "-x"] {
        let from = format!("--from={start}");
        let run = sandbox.add(&["feature", &from]);

        assert_refused(&run, "is not a local branch nor an already fetched");
        assert!(!has_branch(&sandbox, "feature"), "{start}");
    }
}

#[test]
fn should_refuse_a_base_when_it_is_not_a_local_branch() {
    let (sandbox, _) = sandbox_with_lot();

    let run = sandbox.add(&["feature", "--base", "missing"]);

    assert_refused(&run, "--base missing is not a local branch");
    assert!(!has_branch(&sandbox, "feature"));
}

#[test]
fn should_refuse_when_the_start_is_the_branch_to_create() {
    let (sandbox, _) = sandbox_with_lot();
    git_run(&sandbox.main_path(), &["branch", "feature"]);

    let run = sandbox.add(&["feature", "--from", "feature"]);

    assert_refused(&run, "feature cannot be its own base");
}

#[test]
fn should_exit_2_and_adopt_the_base_on_the_next_run_when_it_cannot_be_recorded() {
    let (sandbox, _) = sandbox_with_lot();
    let lock = sandbox.main_path().join(".git/config.lock");
    std::fs::write(&lock, "").unwrap();

    let failed = sandbox.add(&["feature", "--from", LOT]);
    std::fs::remove_file(&lock).unwrap();
    let again = sandbox.add(&["feature", "--from", LOT]);

    assert_eq!(failed.status, 2, "{}", failed.stderr);
    assert_eq!(failed.stdout, "");
    assert!(
        failed.stderr.contains("could not record lot/x as the base"),
        "{}",
        failed.stderr
    );
    assert_eq!(again.status, 0, "{}", again.stderr);
    assert_eq!(sandbox.recorded_base("feature"), LOT);
}

#[test]
fn should_keep_the_base_when_the_hook_reopens_a_worktree_made_by_add() {
    let (sandbox, _) = sandbox_with_lot();
    let worktree = sandbox.added(&["feature", "--from", LOT]);

    let reopened = sandbox.created("feature");

    assert_eq!(reopened, worktree);
    assert_eq!(sandbox.recorded_base("feature"), LOT);
}

#[test]
fn should_register_the_worktree_when_the_checkout_is_covered() {
    let (sandbox, _) = sandbox_with_lot();

    sandbox.added(&["feature", "--from", LOT]);

    assert_eq!(sandbox.main.machine().instance_names().len(), 1);
}

#[test]
fn should_refuse_outside_git() {
    let sandbox = sandbox();
    let outside = tempfile::tempdir().unwrap();

    let run = sandbox
        .main
        .run_in(outside.path(), &["worktree", "add", "feature"]);

    assert_refused(&run, "is not inside a git repository");
}

#[test]
fn should_not_fetch_when_the_remote_branch_was_never_fetched() {
    let (sandbox, _) = sandbox_with_lot();
    let remote = tempfile::tempdir().unwrap();
    git_run(remote.path(), &["init", "-q", "--bare"]);
    let path = remote.path().display().to_string();
    git_run(&sandbox.main_path(), &["remote", "add", "origin", &path]);
    git_run(&sandbox.main_path(), &["push", "-q", "origin", LOT]);
    git_run(
        &sandbox.main_path(),
        &["update-ref", "-d", "refs/remotes/origin/lot/x"],
    );

    let run = sandbox.add(&["feature", "--from", "origin/lot/x"]);

    assert_refused(&run, "is not a local branch nor an already fetched");
    assert!(
        !git_command(
            &sandbox.main_path(),
            &["rev-parse", "--verify", "-q", "refs/remotes/origin/lot/x"]
        )
        .output()
        .unwrap()
        .status
        .success()
    );
}
