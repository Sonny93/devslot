//! The git operations that talk to a remote, for `ds worktree land`. Every
//! call is non interactive, runs from the root of the worktree (so a
//! `pre-push` hook sees that instance), and stops at a shared [`Deadline`].
//! A failure is classified into a closed vocabulary, never copied: git and
//! the server may print a URL with a token.

use std::path::Path;
use std::time::Duration;

use crate::checkout::{CheckoutError, git_failure, run_git_with_environment, run_git_within};
use crate::deadline::{Deadline, timeout_within};
use crate::git_worktree::read_config;
use crate::process::CapturedOutput;

const REMOTE_CALL_TIMEOUT: Duration = Duration::from_secs(60);
const LOCAL_TIMEOUT: Duration = Duration::from_secs(10);
const REMOTE_REFERENCE_PREFIX: &str = "refs/remotes/";
const BRANCH_REFERENCE_PREFIX: &str = "refs/heads/";
const NO_CONFIG_MATCH_EXIT_CODE: i32 = 1;
const BATCH_SSH_COMMAND: &str = "ssh -o BatchMode=yes";
const SSH_COMMAND_VARIABLE: &str = "GIT_SSH_COMMAND";
const SSH_COMMAND_CONFIG_KEY: &str = "core.sshCommand";
const BASE_AND_UPSTREAM_PATTERN: &str = r"^branch\..+\.(devslotbase|merge)$";
const BASE_CONFIG_SUFFIX: &str = ".devslotbase";
const UPSTREAM_CONFIG_SUFFIX: &str = ".merge";
const BRANCH_CONFIG_PREFIX: &str = "branch.";
const STALE_LEASE_MARKER: &str = "stale info";
const NON_INTERACTIVE_ENVIRONMENT: [(&str, &str); 3] = [
    ("GIT_TERMINAL_PROMPT", "0"),
    ("SSH_ASKPASS_REQUIRE", "never"),
    ("GCM_INTERACTIVE", "never"),
];
const AUTH_MARKERS: [&str; 7] = [
    "authentication failed",
    "permission denied",
    "could not read username",
    "could not read password",
    "terminal prompts disabled",
    "host key verification failed",
    "invalid username or password",
];
const NETWORK_MARKERS: [&str; 7] = [
    "could not resolve host",
    "unable to access",
    "connection refused",
    "connection timed out",
    "could not read from remote repository",
    "does not appear to be a git repository",
    "unable to connect",
];
const NON_FAST_FORWARD_MARKERS: [&str; 3] = [
    "non-fast-forward",
    "fetch first",
    "tip of your current branch is behind",
];

/// Why a call to a remote did not work, in the words of the `land:` line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteFailure {
    /// The remote has commits the pushed one does not contain.
    NonFastForward,
    /// The remote or a hook refused (protected branch, `pre-receive`, ...).
    Rejected,
    /// Credentials were missing or wrong.
    Auth,
    /// The remote could not be reached.
    Network,
    /// The call, or the whole budget, ran out of time.
    Timeout,
    /// Several remotes and nothing says which one to push to.
    AmbiguousRemote,
    /// The remote branch moved since it was read.
    Lease,
}

impl RemoteFailure {
    /// The word printed in the `land:` line.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NonFastForward => "non-fast-forward",
            Self::Rejected => "rejected",
            Self::Auth => "auth",
            Self::Network => "network",
            Self::Timeout => "timeout",
            Self::AmbiguousRemote => "ambiguous-remote",
            Self::Lease => "lease",
        }
    }
}

/// Where the base is pushed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushDestination {
    /// The repository has no remote.
    NoRemote,
    /// Several remotes and no `remote.pushDefault` or `branch.<base>.pushRemote`.
    Ambiguous,
    /// The remote git resolves is unusable: a remote branch with another name
    /// than the base, or a remote that does not exist.
    Unusable,
    /// This remote, under the name of the base.
    Remote(String),
}

/// The remote `base` is pushed to: what `git` resolves as `<base>@{push}`,
/// else the configured push remote, else the only remote. Only the git
/// config of the repository decides, never a file of the branch.
pub fn resolve_push_destination(
    directory: &Path,
    base: &str,
) -> Result<PushDestination, CheckoutError> {
    let remotes = list_remotes(directory)?;
    if remotes.is_empty() {
        return Ok(PushDestination::NoRemote);
    }
    if let Some(destination) = resolve_symbolic_destination(directory, base, &remotes)? {
        return Ok(destination);
    }
    resolve_configured_destination(directory, base, &remotes)
}

pub(crate) fn list_remotes(directory: &Path) -> Result<Vec<String>, CheckoutError> {
    let output = run_git_within(directory, ["remote"], LOCAL_TIMEOUT)?;
    if !output.status.success() {
        return Err(git_failure("remote", &output));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|name| !name.is_empty() && !name.starts_with('-'))
        .map(str::to_owned)
        .collect())
}

fn resolve_symbolic_destination(
    directory: &Path,
    base: &str,
    remotes: &[String],
) -> Result<Option<PushDestination>, CheckoutError> {
    let expression = format!("{base}@{{push}}");
    let output = run_git_within(
        directory,
        [
            "rev-parse",
            "--symbolic-full-name",
            "--end-of-options",
            expression.as_str(),
        ],
        LOCAL_TIMEOUT,
    )?;
    if !output.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let name = text.lines().last().unwrap_or_default().trim();
    let Some(tracking) = name.strip_prefix(REMOTE_REFERENCE_PREFIX) else {
        return Ok(Some(PushDestination::Unusable));
    };
    Ok(Some(destination_from_tracking(tracking, base, remotes)))
}

fn destination_from_tracking(tracking: &str, base: &str, remotes: &[String]) -> PushDestination {
    let owner = remotes
        .iter()
        .filter(|remote| {
            tracking
                .strip_prefix(remote.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|remote| remote.len());
    let Some(remote) = owner else {
        return PushDestination::Unusable;
    };
    if tracking[remote.len() + 1..] != *base {
        return PushDestination::Unusable;
    }
    PushDestination::Remote(remote.clone())
}

fn resolve_configured_destination(
    directory: &Path,
    base: &str,
    remotes: &[String],
) -> Result<PushDestination, CheckoutError> {
    let keys = [
        format!("branch.{base}.pushRemote"),
        "remote.pushDefault".to_owned(),
        format!("branch.{base}.remote"),
    ];
    for key in keys {
        let Some(name) = read_config(directory, &key)? else {
            continue;
        };
        if remotes.contains(&name) {
            return Ok(PushDestination::Remote(name));
        }
        return Ok(PushDestination::Unusable);
    }
    match remotes {
        [only] => Ok(PushDestination::Remote(only.clone())),
        _ => Ok(PushDestination::Ambiguous),
    }
}

/// How many commits `base` has that `remote` does not know of, from the
/// remote-tracking branch as it was last fetched; zero when there is none.
/// Only informational.
pub fn count_unpushed_commits(directory: &Path, remote: &str, base: &str) -> usize {
    let range =
        format!("{REMOTE_REFERENCE_PREFIX}{remote}/{base}..{BRANCH_REFERENCE_PREFIX}{base}");
    let Ok(output) = run_git_within(
        directory,
        ["rev-list", "--count", range.as_str(), "--"],
        LOCAL_TIMEOUT,
    ) else {
        return 0;
    };
    if !output.status.success() {
        return 0;
    }
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .unwrap_or(0)
}

/// The commit `reference` points to, in full.
pub fn commit_id(directory: &Path, reference: &str) -> Result<String, CheckoutError> {
    let peeled = format!("{reference}^{{commit}}");
    let output = run_git_within(
        directory,
        ["rev-parse", "--verify", "--end-of-options", peeled.as_str()],
        LOCAL_TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(git_failure("rev-parse", &output));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Pushes the commit `commit` to `refs/heads/<name>` of `remote`, never forced.
pub fn push_commit(
    directory: &Path,
    remote: &str,
    (commit, name): (&str, &str),
    deadline: Deadline,
) -> Result<(), RemoteFailure> {
    let refspec = format!("{commit}:{BRANCH_REFERENCE_PREFIX}{name}");
    let output = run_remote(directory, ["push", remote, refspec.as_str()], deadline)?;
    if output.status.success() {
        return Ok(());
    }
    Err(classify_failure(&output))
}

/// The commit of `refs/heads/<branch>` on `remote`; `None` when it is not there.
pub fn remote_branch_commit(
    directory: &Path,
    remote: &str,
    branch: &str,
    deadline: Deadline,
) -> Result<Option<String>, RemoteFailure> {
    let reference = format!("{BRANCH_REFERENCE_PREFIX}{branch}");
    let output = run_remote(
        directory,
        ["ls-remote", "--heads", remote, reference.as_str()],
        deadline,
    )?;
    if !output.status.success() {
        return Err(classify_failure(&output));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(text.lines().find_map(|line| {
        let (commit, name) = line.split_once('\t')?;
        (name == reference).then(|| commit.to_owned())
    }))
}

/// Fetches `refs/heads/<branch>` of `remote` and gives its commit, so it can
/// be compared with local commits.
pub fn fetch_remote_branch(
    directory: &Path,
    remote: &str,
    branch: &str,
    deadline: Deadline,
) -> Result<String, RemoteFailure> {
    let reference = format!("{BRANCH_REFERENCE_PREFIX}{branch}");
    let output = run_remote(
        directory,
        ["fetch", "--quiet", "--no-tags", remote, reference.as_str()],
        deadline,
    )?;
    if !output.status.success() {
        return Err(classify_failure(&output));
    }
    commit_id(directory, "FETCH_HEAD").map_err(|_| RemoteFailure::Rejected)
}

/// Deletes `refs/heads/<branch>` of `remote` only while it is still at
/// `expected_commit`.
pub fn delete_remote_branch(
    directory: &Path,
    remote: &str,
    (branch, expected_commit): (&str, &str),
    deadline: Deadline,
) -> Result<(), RemoteFailure> {
    let lease = format!("--force-with-lease={BRANCH_REFERENCE_PREFIX}{branch}:{expected_commit}");
    let deletion = format!(":{BRANCH_REFERENCE_PREFIX}{branch}");
    let output = run_remote(
        directory,
        ["push", lease.as_str(), remote, deletion.as_str()],
        deadline,
    )?;
    if output.status.success() {
        return Ok(());
    }
    Err(classify_deletion_failure(&output))
}

/// Whether every commit of `commit` that `upstream` lacks has a patch-equivalent
/// one in `upstream` (`git cherry`): a branch rebased after it was pushed.
pub fn is_contained_by_patches(
    directory: &Path,
    upstream: &str,
    commit: &str,
) -> Result<bool, CheckoutError> {
    let output = run_git_within(
        directory,
        ["cherry", "--end-of-options", upstream, commit],
        LOCAL_TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(git_failure("cherry", &output));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(text.lines().all(|line| line.starts_with("- ")))
}

/// Whether another local branch has `branch` as the base it was created from
/// or as its upstream, a worktree or not.
pub fn is_branch_referenced_by_another(
    main_root: &Path,
    branch: &str,
) -> Result<bool, CheckoutError> {
    let output = run_git_within(
        main_root,
        [
            "config",
            "--get-regexp",
            "--end-of-options",
            BASE_AND_UPSTREAM_PATTERN,
        ],
        LOCAL_TIMEOUT,
    )?;
    if output.status.code() == Some(NO_CONFIG_MATCH_EXIT_CODE) {
        return Ok(false);
    }
    if !output.status.success() {
        return Err(git_failure("config", &output));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(text
        .lines()
        .filter_map(|line| line.split_once(' '))
        .any(|(key, value)| references_branch((key, value), branch)))
}

fn references_branch((key, value): (&str, &str), branch: &str) -> bool {
    let Some(rest) = key.strip_prefix(BRANCH_CONFIG_PREFIX) else {
        return false;
    };
    if let Some(owner) = rest.strip_suffix(BASE_CONFIG_SUFFIX) {
        return owner != branch && value == branch;
    }
    let Some(owner) = rest.strip_suffix(UPSTREAM_CONFIG_SUFFIX) else {
        return false;
    };
    owner != branch && value.strip_prefix(BRANCH_REFERENCE_PREFIX) == Some(branch)
}

fn run_remote<const COUNT: usize>(
    directory: &Path,
    arguments: [&str; COUNT],
    deadline: Deadline,
) -> Result<CapturedOutput, RemoteFailure> {
    let timeout =
        timeout_within(Some(deadline), REMOTE_CALL_TIMEOUT).map_err(|_| RemoteFailure::Timeout)?;
    let ssh_command = batch_ssh_command(directory);
    let mut environment = NON_INTERACTIVE_ENVIRONMENT.to_vec();
    if let Some(command) = ssh_command.as_deref() {
        environment.push((SSH_COMMAND_VARIABLE, command));
    }
    run_git_with_environment(directory, arguments, &environment, timeout)
        .map_err(|error| failure_of_run(&error))
}

/// `ssh` that never asks anything, unless the user chose their own command.
fn batch_ssh_command(directory: &Path) -> Option<String> {
    if std::env::var_os(SSH_COMMAND_VARIABLE).is_some() {
        return None;
    }
    match read_config(directory, SSH_COMMAND_CONFIG_KEY) {
        Ok(None) => Some(BATCH_SSH_COMMAND.to_owned()),
        Ok(Some(_)) | Err(_) => None,
    }
}

const fn failure_of_run(error: &CheckoutError) -> RemoteFailure {
    match error {
        CheckoutError::GitTimedOut { .. } | CheckoutError::Budget(_) => RemoteFailure::Timeout,
        _ => RemoteFailure::Rejected,
    }
}

fn classify_deletion_failure(output: &CapturedOutput) -> RemoteFailure {
    let text = lowercase_stderr(output);
    if text.contains(STALE_LEASE_MARKER) {
        return RemoteFailure::Lease;
    }
    classify_text(&text)
}

fn classify_failure(output: &CapturedOutput) -> RemoteFailure {
    classify_text(&lowercase_stderr(output))
}

fn lowercase_stderr(output: &CapturedOutput) -> String {
    String::from_utf8_lossy(&output.stderr).to_lowercase()
}

fn classify_text(text: &str) -> RemoteFailure {
    if text.contains("[remote rejected]") || text.contains("hook declined") {
        return RemoteFailure::Rejected;
    }
    if contains_any(text, &AUTH_MARKERS) {
        return RemoteFailure::Auth;
    }
    if contains_any(text, &NON_FAST_FORWARD_MARKERS) {
        return RemoteFailure::NonFastForward;
    }
    if contains_any(text, &NETWORK_MARKERS) {
        return RemoteFailure::Network;
    }
    RemoteFailure::Rejected
}

fn contains_any(text: &str, markers: &[&str]) -> bool {
    markers.iter().any(|marker| text.contains(marker))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_classify_a_non_fast_forward_refusal_as_such() {
        let text =
            " ! [rejected]        main -> main (non-fast-forward)\nerror: failed to push some refs";

        assert_eq!(classify_text(text), RemoteFailure::NonFastForward);
    }

    #[test]
    fn should_classify_a_hook_decline_as_rejected_even_with_a_failed_push_line() {
        let text = " ! [remote rejected] main -> main (pre-receive hook declined)\nerror: failed to push some refs";

        assert_eq!(classify_text(text), RemoteFailure::Rejected);
    }

    #[test]
    fn should_classify_missing_credentials_as_auth() {
        let text =
            "fatal: could not read username for 'https://example.test': terminal prompts disabled";

        assert_eq!(classify_text(text), RemoteFailure::Auth);
    }

    #[test]
    fn should_classify_an_unreachable_remote_as_network() {
        let text = "fatal: could not read from remote repository.";

        assert_eq!(classify_text(text), RemoteFailure::Network);
    }

    #[test]
    fn should_classify_an_unknown_failure_as_rejected() {
        assert_eq!(classify_text("something new"), RemoteFailure::Rejected);
    }

    #[test]
    fn should_pick_the_longest_remote_when_a_tracking_branch_has_slashes() {
        let remotes = ["team".to_owned(), "team/fork".to_owned()];

        let destination = destination_from_tracking("team/fork/main", "main", &remotes);

        assert_eq!(destination, PushDestination::Remote("team/fork".to_owned()));
    }

    #[test]
    fn should_refuse_a_destination_branch_named_otherwise_than_the_base() {
        let remotes = ["origin".to_owned()];

        let destination = destination_from_tracking("origin/release", "main", &remotes);

        assert_eq!(destination, PushDestination::Unusable);
    }

    #[test]
    fn should_see_a_base_recorded_by_another_branch_as_a_reference() {
        assert!(references_branch(
            ("branch.other.devslotbase", "feature"),
            "feature"
        ));
    }

    #[test]
    fn should_see_an_upstream_of_another_branch_as_a_reference() {
        assert!(references_branch(
            ("branch.other.merge", "refs/heads/feature"),
            "feature"
        ));
    }

    #[test]
    fn should_ignore_what_the_branch_records_about_itself() {
        assert!(!references_branch(
            ("branch.feature.merge", "refs/heads/feature"),
            "feature"
        ));
    }
}
