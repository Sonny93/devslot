#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Which local branch goes with a removed worktree, when its base is not the
//! branch of the main checkout.

mod support;

use std::path::PathBuf;

use support::Run;
use support::sandbox::{Sandbox, commit_file, git_output, git_run, sandbox};

const LOT: &str = "lot/x";

fn sandbox_with_lot() -> Sandbox {
    let sandbox = sandbox();
    git_run(&sandbox.main_path(), &["branch", LOT]);
    sandbox
}

fn worktree_with_a_commit(sandbox: &Sandbox, name: &str) -> PathBuf {
    let worktree = sandbox.added(&[name, "--from", LOT]);
    commit_file(&worktree, &format!("{name}.txt"), "work\n");
    worktree
}

fn remove(sandbox: &Sandbox, name: &str) -> Run {
    let run = sandbox
        .main
        .run_in(&sandbox.main_path(), &["worktree", "rm", name, "--yes"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    run
}

fn listed(sandbox: &Sandbox, branch: &str) -> String {
    git_output(&sandbox.main_path(), &["branch", "--list", branch])
}

#[test]
fn should_delete_the_branch_delivered_on_its_base_and_keep_the_unmerged_neighbour() {
    let sandbox = sandbox_with_lot();
    let delivered = worktree_with_a_commit(&sandbox, "delivered");
    worktree_with_a_commit(&sandbox, "neighbour");
    assert_eq!(sandbox.land_in(&delivered, &[]).status, 0);

    remove(&sandbox, "delivered");

    assert_eq!(listed(&sandbox, "delivered"), "");
    assert_ne!(listed(&sandbox, "neighbour"), "");
    assert_eq!(sandbox.recorded_base("neighbour"), LOT);
}

#[test]
fn should_keep_the_branch_and_name_both_branches_when_it_is_in_neither() {
    let sandbox = sandbox_with_lot();
    worktree_with_a_commit(&sandbox, "feature");

    let run = remove(&sandbox, "feature");

    let expected = format!("not merged into {} nor into {LOT}", sandbox.main_branch());
    assert!(run.stderr.contains(&expected), "{}", run.stderr);
    assert_ne!(listed(&sandbox, "feature"), "");
}

#[test]
fn should_keep_the_branch_when_its_base_no_longer_exists() {
    let sandbox = sandbox_with_lot();
    let worktree = worktree_with_a_commit(&sandbox, "feature");
    assert_eq!(sandbox.land_in(&worktree, &[]).status, 0);
    git_run(&sandbox.main_path(), &["branch", "-q", "-D", LOT]);

    remove(&sandbox, "feature");

    assert_ne!(listed(&sandbox, "feature"), "");
}
