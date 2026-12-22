//! The publication step of `ds worktree land`: pushes the base after the
//! fast-forward and, when it is safe, deletes the branch of the worktree on
//! the remote. It never fails: every problem becomes a word of the `land:`
//! line, which is what an agent reads.

use std::path::Path;
use std::time::Duration;

use crate::checkout::CheckoutError;
use crate::cli::exit_code;
use crate::deadline::Deadline;
use crate::git_remote::{
    PushDestination, RemoteFailure, commit_id, count_unpushed_commits, delete_remote_branch,
    fetch_remote_branch, is_branch_referenced_by_another, is_contained_by_patches, push_commit,
    remote_branch_commit, resolve_push_destination,
};
use crate::git_worktree::is_ancestor;

const PUBLICATION_BUDGET: Duration = Duration::from_secs(90);
const BRANCH_REFERENCE_PREFIX: &str = "refs/heads/";
const LAND_LINE_PREFIX: &str = "land: ";

/// What the push of the base is going to be, known before the fast-forward.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushPlan {
    /// `[land] push = false`.
    Disabled,
    /// The repository has no remote.
    NoRemote,
    /// Nothing can be pushed: several remotes and none chosen, or an unusable one.
    Blocked(RemoteFailure),
    /// Push to `remote`; `unpushed_commits` of the base are on no remote yet.
    Push {
        /// The remote the base goes to.
        remote: String,
        /// The commits of the base that no remote has yet.
        unpushed_commits: usize,
    },
}

impl PushPlan {
    /// Reads the destination from the git config of the repository, and how
    /// many commits of `target` the remote lacks, before `target` moves.
    pub fn prepare(
        is_push_enabled: bool,
        worktree_root: &Path,
        target: &str,
    ) -> Result<Self, CheckoutError> {
        if !is_push_enabled {
            return Ok(Self::Disabled);
        }
        Ok(match resolve_push_destination(worktree_root, target)? {
            PushDestination::NoRemote => Self::NoRemote,
            PushDestination::Ambiguous => Self::Blocked(RemoteFailure::AmbiguousRemote),
            PushDestination::Unusable => Self::Blocked(RemoteFailure::Rejected),
            PushDestination::Remote(remote) => Self::Push {
                unpushed_commits: count_unpushed_commits(worktree_root, &remote, target),
                remote,
            },
        })
    }
}

/// The checkouts and branches a publication works on.
pub struct PublishRequest<'a> {
    /// The root of the linked worktree: pushes run from here.
    pub worktree_root: &'a Path,
    /// The root of the main checkout.
    pub main_root: &'a Path,
    /// The branch of the worktree.
    pub branch: &'a str,
    /// The base branch the worktree was landed on.
    pub target: &'a str,
    /// The commit the base was at before the fast-forward.
    pub previous_base: &'a str,
    /// The commit the remote base was last seen at, when it holds nothing of
    /// the landing.
    pub remote_base: Option<&'a str>,
}

/// How the base or the branch ended up on the remote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Pushed or already there; for the branch: nothing to push, the base carries it.
    NotNeeded,
    /// Pushed.
    Pushed,
    /// `[land] push = false`.
    Disabled,
    /// The repository has no remote.
    NoRemote,
    /// Not pushed, for this reason.
    NotPushed(RemoteFailure),
}

impl Outcome {
    fn describe(self) -> String {
        match self {
            Self::NotNeeded => "not-needed".to_owned(),
            Self::Pushed => "pushed".to_owned(),
            Self::Disabled => "disabled".to_owned(),
            Self::NoRemote => "no-remote".to_owned(),
            Self::NotPushed(reason) => format!("not-pushed({})", reason.as_str()),
        }
    }
}

/// Why the branch stays on the remote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptReason {
    /// The remote branch has a commit the pushed base does not contain.
    NotMerged,
    /// Another local branch has it as its base or its upstream.
    InUse,
    /// The branch is not named like the folder of the worktree.
    NotNamedLikeWorktree,
    /// The remote branch moved while it was being deleted.
    Lease,
    /// The remote refused the deletion.
    Rejected,
    /// The remote could not be reached.
    Network,
    /// Out of time.
    Timeout,
    /// The base was not pushed.
    BaseNotPushed,
    /// `[land] push = false`.
    Disabled,
    /// The repository has no remote.
    NoRemote,
}

impl KeptReason {
    const fn as_str(self) -> &'static str {
        match self {
            Self::NotMerged => "not-merged",
            Self::InUse => "in-use",
            Self::NotNamedLikeWorktree => "not-named-like-worktree",
            Self::Lease => "lease",
            Self::Rejected => "rejected",
            Self::Network => "network",
            Self::Timeout => "timeout",
            Self::BaseNotPushed => "base-not-pushed",
            Self::Disabled => "disabled",
            Self::NoRemote => "no-remote",
        }
    }

    /// Whether running the landing again could not delete the branch either.
    const fn is_definitive(self) -> bool {
        matches!(
            self,
            Self::NotMerged
                | Self::InUse
                | Self::NotNamedLikeWorktree
                | Self::Disabled
                | Self::NoRemote
        )
    }

    const fn explanation(self) -> &'static str {
        match self {
            Self::NotMerged => "it has commits the pushed base does not contain",
            Self::InUse => "another branch uses it as its base or its upstream",
            Self::NotNamedLikeWorktree => "it is not named like the folder of the worktree",
            Self::Lease => "it moved while it was being deleted",
            Self::Rejected => "the remote refused the deletion",
            Self::Network => "the remote could not be reached",
            Self::Timeout => "the time budget ran out",
            Self::BaseNotPushed => "the base was not pushed",
            Self::Disabled => "pushing is disabled",
            Self::NoRemote => "there is no remote",
        }
    }
}

impl From<RemoteFailure> for KeptReason {
    fn from(failure: RemoteFailure) -> Self {
        match failure {
            RemoteFailure::Lease => Self::Lease,
            RemoteFailure::Network => Self::Network,
            RemoteFailure::Timeout => Self::Timeout,
            RemoteFailure::NonFastForward
            | RemoteFailure::Rejected
            | RemoteFailure::Auth
            | RemoteFailure::AmbiguousRemote => Self::Rejected,
        }
    }
}

/// What became of the branch of the worktree on the remote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteBranch {
    /// Deleted.
    Deleted,
    /// It was not on the remote.
    Absent,
    /// Left in place.
    Kept(KeptReason),
}

impl RemoteBranch {
    fn describe(self) -> String {
        match self {
            Self::Deleted => "deleted".to_owned(),
            Self::Absent => "absent".to_owned(),
            Self::Kept(reason) => format!("kept({})", reason.as_str()),
        }
    }
}

/// What the publication did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Publication {
    base: Outcome,
    branch: Outcome,
    remote_branch: RemoteBranch,
    remote: Option<String>,
    unpushed_commits: usize,
}

impl Publication {
    fn without_remote(base_and_branch: Outcome, reason: KeptReason) -> Self {
        Self {
            base: base_and_branch,
            branch: base_and_branch,
            remote_branch: RemoteBranch::Kept(reason),
            remote: None,
            unpushed_commits: 0,
        }
    }

    /// Whether nothing is left to do about the branch of the worktree on the
    /// remote: it is gone, or it stays for good.
    pub const fn is_remote_branch_settled(&self) -> bool {
        match self.remote_branch {
            RemoteBranch::Deleted | RemoteBranch::Absent => true,
            RemoteBranch::Kept(reason) => reason.is_definitive(),
        }
    }

    /// 3 when the base is not on the remote, else 0.
    pub const fn exit_code(&self) -> u8 {
        match self.base {
            Outcome::NotPushed(_) => exit_code::BASE_NOT_PUSHED,
            _ => exit_code::SUCCESS,
        }
    }

    /// The `base=` word of the `land:` line.
    pub fn base_word(&self) -> String {
        self.base.describe()
    }

    /// The `remote-branch=` word of the `land:` line.
    pub fn remote_branch_word(&self) -> String {
        self.remote_branch.describe()
    }

    /// The contractual line, the one an agent reads.
    pub fn land_line(&self) -> String {
        format!(
            "{LAND_LINE_PREFIX}base={} branch={} remote-branch={}\n",
            self.base.describe(),
            self.branch.describe(),
            self.remote_branch.describe()
        )
    }

    /// The lines for a person on stdout: what reached the remote.
    pub fn describe_published(&self, request: &PublishRequest) -> String {
        let Some(remote) = self.remote.as_deref() else {
            return String::new();
        };
        let mut lines = Vec::new();
        if self.base == Outcome::Pushed {
            lines.push(describe_base_push(
                remote,
                request.target,
                self.unpushed_commits,
            ));
        }
        if self.branch == Outcome::Pushed {
            lines.push(format!(
                "pushed {} to {remote} instead, so the work is safe there",
                request.branch
            ));
        }
        lines.extend(self.describe_remote_branch(remote, request.branch));
        join_lines(&lines)
    }

    fn describe_remote_branch(&self, remote: &str, branch: &str) -> Option<String> {
        match self.remote_branch {
            RemoteBranch::Deleted => Some(format!("deleted {branch} on {remote}")),
            RemoteBranch::Kept(reason) if self.base == Outcome::Pushed => Some(format!(
                "kept {branch} on {remote}: {}",
                reason.explanation()
            )),
            RemoteBranch::Absent | RemoteBranch::Kept(_) => None,
        }
    }

    /// The warnings on stderr: what did not reach the remote, and what to do.
    pub fn describe_problems(&self, request: &PublishRequest) -> String {
        let mut lines = Vec::new();
        if let Outcome::NotPushed(reason) = self.base {
            lines.push(describe_base_problem(
                reason,
                request.target,
                self.remote.as_deref(),
            ));
        }
        if let Outcome::NotPushed(reason) = self.branch {
            lines.push(format!(
                "ds: warning: {} was not pushed either ({})",
                request.branch,
                reason.as_str()
            ));
        }
        join_lines(&lines)
    }
}

fn join_lines(lines: &[String]) -> String {
    lines.iter().fold(String::new(), |mut text, line| {
        text.push_str(line);
        text.push('\n');
        text
    })
}

fn describe_base_push(remote: &str, target: &str, unpushed_commits: usize) -> String {
    if unpushed_commits == 0 {
        return format!("pushed {target} to {remote}");
    }
    let noun = if unpushed_commits == 1 {
        "commit"
    } else {
        "commits"
    };
    format!(
        "pushed {target} to {remote} ({unpushed_commits} {noun} of {target} outside this branch pushed too)"
    )
}

fn describe_base_problem(reason: RemoteFailure, target: &str, remote: Option<&str>) -> String {
    let destination = remote.map_or_else(String::new, |name| format!(" to {name}"));
    let advice = match reason {
        RemoteFailure::NonFastForward => format!(
            "the remote {target} has commits this branch does not contain; fetch, rebase this branch on them and run ds worktree land again"
        ),
        RemoteFailure::Rejected | RemoteFailure::Lease => format!(
            "the remote or a hook refused it; if {target} is protected, set `[land] push = false` in devslot.toml and open a pull request"
        ),
        RemoteFailure::Auth => "credentials are missing or refused (nothing is asked)".to_owned(),
        RemoteFailure::Network => "the remote could not be reached".to_owned(),
        RemoteFailure::Timeout => "the time budget ran out".to_owned(),
        RemoteFailure::AmbiguousRemote => {
            "several remotes and none is chosen; run `git config remote.pushDefault <name>`"
                .to_owned()
        }
    };
    format!("ds: warning: {target} was not pushed{destination}: {advice}")
}

/// Publishes after the fast-forward, according to `plan`.
pub fn publish(plan: &PushPlan, request: &PublishRequest, deadline: Deadline) -> Publication {
    match plan {
        PushPlan::Disabled => Publication::without_remote(Outcome::Disabled, KeptReason::Disabled),
        PushPlan::NoRemote => Publication::without_remote(Outcome::NoRemote, KeptReason::NoRemote),
        PushPlan::Blocked(reason) => {
            Publication::without_remote(Outcome::NotPushed(*reason), KeptReason::BaseNotPushed)
        }
        PushPlan::Push {
            remote,
            unpushed_commits,
        } => publish_to(remote, *unpushed_commits, request, deadline),
    }
}

fn publish_to(
    remote: &str,
    unpushed_commits: usize,
    request: &PublishRequest,
    command_deadline: Deadline,
) -> Publication {
    let budget = command_deadline.remaining().min(PUBLICATION_BUDGET);
    let deadline = Deadline::starting_now(budget);
    let (base, branch, remote_branch) = match push_base(remote, request, deadline) {
        Ok(base_commit) => (
            Outcome::Pushed,
            Outcome::NotNeeded,
            settle_remote_branch(remote, &base_commit, request, deadline),
        ),
        Err(reason) => (
            Outcome::NotPushed(reason),
            push_branch_unless_timed_out(reason, remote, request, deadline),
            RemoteBranch::Kept(KeptReason::BaseNotPushed),
        ),
    };
    Publication {
        base,
        branch,
        remote_branch,
        remote: Some(remote.to_owned()),
        unpushed_commits,
    }
}

/// Pushes the base; gives the commit the remote base is at.
fn push_base(
    remote: &str,
    request: &PublishRequest,
    deadline: Deadline,
) -> Result<String, RemoteFailure> {
    let reference = format!("{BRANCH_REFERENCE_PREFIX}{}", request.target);
    let base_commit =
        commit_id(request.main_root, &reference).map_err(|_| RemoteFailure::Rejected)?;
    let pushed = push_commit(
        request.worktree_root,
        remote,
        (&base_commit, request.target),
        deadline,
    );
    match pushed {
        Ok(()) => Ok(base_commit),
        Err(RemoteFailure::NonFastForward) => {
            recover_from_non_fast_forward(remote, request, deadline)
        }
        Err(reason) => Err(reason),
    }
}

/// Another delivery may have passed: the remote base then already holds the
/// branch, which is a success.
fn recover_from_non_fast_forward(
    remote: &str,
    request: &PublishRequest,
    deadline: Deadline,
) -> Result<String, RemoteFailure> {
    let remote_commit =
        fetch_remote_branch(request.worktree_root, remote, request.target, deadline)
            .map_err(|_| RemoteFailure::NonFastForward)?;
    let branch_reference = format!("{BRANCH_REFERENCE_PREFIX}{}", request.branch);
    match is_ancestor(request.worktree_root, &branch_reference, &remote_commit) {
        Ok(true) => Ok(remote_commit),
        Ok(false) | Err(_) => Err(RemoteFailure::NonFastForward),
    }
}

fn push_branch_unless_timed_out(
    base_failure: RemoteFailure,
    remote: &str,
    request: &PublishRequest,
    deadline: Deadline,
) -> Outcome {
    if base_failure == RemoteFailure::Timeout {
        return Outcome::NotPushed(RemoteFailure::Timeout);
    }
    push_branch(remote, request, deadline)
}

fn push_branch(remote: &str, request: &PublishRequest, deadline: Deadline) -> Outcome {
    let reference = format!("{BRANCH_REFERENCE_PREFIX}{}", request.branch);
    let Ok(branch_commit) = commit_id(request.worktree_root, &reference) else {
        return Outcome::NotPushed(RemoteFailure::Rejected);
    };
    let pushed = push_commit(
        request.worktree_root,
        remote,
        (&branch_commit, request.branch),
        deadline,
    );
    match pushed {
        Ok(()) => Outcome::Pushed,
        Err(reason) => Outcome::NotPushed(reason),
    }
}

fn settle_remote_branch(
    remote: &str,
    base_commit: &str,
    request: &PublishRequest,
    deadline: Deadline,
) -> RemoteBranch {
    let found = remote_branch_commit(request.worktree_root, remote, request.branch, deadline);
    let remote_commit = match found {
        Ok(Some(commit)) => commit,
        Ok(None) => return RemoteBranch::Absent,
        Err(failure) => return RemoteBranch::Kept(failure.into()),
    };
    if let Some(reason) = reason_to_keep(request, &remote_commit, base_commit) {
        return RemoteBranch::Kept(reason);
    }
    let deleted = delete_remote_branch(
        request.worktree_root,
        remote,
        (request.branch, &remote_commit),
        deadline,
    );
    match deleted {
        Ok(()) => RemoteBranch::Deleted,
        Err(failure) => RemoteBranch::Kept(failure.into()),
    }
}

fn reason_to_keep(
    request: &PublishRequest,
    remote_commit: &str,
    base_commit: &str,
) -> Option<KeptReason> {
    if !is_named_like_worktree(request) {
        return Some(KeptReason::NotNamedLikeWorktree);
    }
    match is_branch_referenced_by_another(request.main_root, request.branch) {
        Ok(false) => {}
        Ok(true) | Err(_) => return Some(KeptReason::InUse),
    }
    for known_base in [Some(request.previous_base), request.remote_base]
        .into_iter()
        .flatten()
    {
        match is_ancestor(request.worktree_root, remote_commit, known_base) {
            Ok(false) => {}
            Ok(true) | Err(_) => return Some(KeptReason::NotMerged),
        }
    }
    match is_ancestor(request.worktree_root, remote_commit, base_commit) {
        Ok(true) => return None,
        Ok(false) => {}
        Err(_) => return Some(KeptReason::NotMerged),
    }
    match is_contained_by_patches(request.worktree_root, base_commit, remote_commit) {
        Ok(true) => None,
        Ok(false) | Err(_) => Some(KeptReason::NotMerged),
    }
}

fn is_named_like_worktree(request: &PublishRequest) -> bool {
    request
        .worktree_root
        .file_name()
        .is_some_and(|name| name == request.branch)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn publication(base: Outcome, remote_branch: RemoteBranch) -> Publication {
        Publication {
            base,
            branch: Outcome::NotNeeded,
            remote_branch,
            remote: Some("origin".to_owned()),
            unpushed_commits: 0,
        }
    }

    #[test]
    fn should_print_the_closed_vocabulary_when_the_base_is_pushed_and_the_branch_deleted() {
        let line = publication(Outcome::Pushed, RemoteBranch::Deleted).land_line();

        assert_eq!(
            line,
            "land: base=pushed branch=not-needed remote-branch=deleted\n"
        );
    }

    #[test]
    fn should_name_the_reasons_when_the_base_is_not_pushed() {
        let line = publication(
            Outcome::NotPushed(RemoteFailure::AmbiguousRemote),
            RemoteBranch::Kept(KeptReason::BaseNotPushed),
        )
        .land_line();

        assert_eq!(
            line,
            "land: base=not-pushed(ambiguous-remote) branch=not-needed remote-branch=kept(base-not-pushed)\n"
        );
    }

    #[test]
    fn should_exit_with_the_base_not_pushed_code_only_when_the_base_is_not_pushed() {
        let refused = publication(
            Outcome::NotPushed(RemoteFailure::Rejected),
            RemoteBranch::Absent,
        );
        let disabled = Publication::without_remote(Outcome::Disabled, KeptReason::Disabled);

        assert_eq!(refused.exit_code(), exit_code::BASE_NOT_PUSHED);
        assert_eq!(disabled.exit_code(), exit_code::SUCCESS);
    }

    #[test]
    fn should_count_the_commits_of_the_base_pushed_with_the_branch() {
        assert_eq!(
            describe_base_push("origin", "main", 2),
            "pushed main to origin (2 commits of main outside this branch pushed too)"
        );
        assert_eq!(
            describe_base_push("origin", "main", 0),
            "pushed main to origin"
        );
    }

    #[test]
    fn should_name_the_configuration_key_when_the_remote_refuses_the_base() {
        let line = describe_base_problem(RemoteFailure::Rejected, "main", Some("origin"));

        assert!(line.contains("[land] push = false"), "{line}");
    }

    #[test]
    fn should_give_the_command_to_run_when_the_remote_is_ambiguous() {
        let line = describe_base_problem(RemoteFailure::AmbiguousRemote, "main", None);

        assert!(
            line.contains("git config remote.pushDefault <name>"),
            "{line}"
        );
    }
}
