//! `ds worktree add`: a worktree on a branch of the same name, started from a
//! chosen branch, with the base `ds worktree land` advances recorded in the
//! git config. It never fetches and prints the path as the only line on stdout.

use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use thiserror::Error;

use super::machine::Machine;
use super::worktree_creation::{
    CreationFailure, Placement, WORKTREE_CREATE_BUDGET, add_worktree, canonical_path, lock_wait,
    place_worktree, register_worktree, reopen_worktree, validate_name,
};
use crate::checkout::CheckoutError;
use crate::cli::args::WorktreeAddArguments;
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::deadline::Deadline;
use crate::error::ToolError;
use crate::git_remote::list_remotes;
use crate::git_worktree::{
    BaseReference, base_config_key, base_reference, branch_exists, commits_between, current_branch,
    is_branch_name, read_config, record_branch_base, reference_exists,
};
use crate::global_config::GlobalConfig;
use crate::kept_worktrees;
use crate::session_leases;
use crate::worktree_lock::{LockPurpose, WorktreeKey, WorktreeLock};

/// Another git command may hold the lock of the config for a moment.
const RECORD_ATTEMPTS: u32 = 3;
const RECORD_RETRY_PAUSE: Duration = Duration::from_millis(500);
const UNUSABLE_BRANCH_NAME: &str = "git does not accept it as a branch name";

/// Why the request cannot be served; nothing was changed.
#[derive(Debug, Error)]
enum Refusal {
    #[error(
        "{0} is not a local branch nor an already fetched remote branch (a tag or a commit is not accepted, and ds never fetches)"
    )]
    UnknownStart(String),
    #[error("--base {0} is not a local branch")]
    UnknownBase(String),
    #[error("{0} cannot be its own base")]
    OwnBase(String),
    #[error(
        "{name} already exists with {recorded} and {requested} is asked for; nothing was changed"
    )]
    OtherBase {
        name: String,
        recorded: String,
        requested: String,
    },
    #[error("{} is not on the branch {name}; nothing was changed", path.display())]
    OtherBranch { path: PathBuf, name: String },
}

#[derive(Debug, Error)]
enum AddFailure {
    #[error(transparent)]
    Refused(#[from] Refusal),
    #[error(transparent)]
    Creation(#[from] CreationFailure),
    #[error(transparent)]
    Checkout(#[from] CheckoutError),
    #[error(transparent)]
    Tool(#[from] ToolError),
    #[error("could not record {base} as the base of {name}: {source}; run the command again")]
    BaseNotRecorded {
        base: String,
        name: String,
        source: CheckoutError,
    },
}

impl AddFailure {
    const fn exit_code(&self) -> u8 {
        match self {
            Self::Refused(_)
            | Self::Creation(
                CreationFailure::NotInGit(_)
                | CreationFailure::TargetExists(_)
                | CreationFailure::HalfCreated(_)
                | CreationFailure::Locked(_)
                | CreationFailure::CreationInProgress(_),
            ) => exit_code::ERROR,
            Self::Creation(failure) => failure.exit_code(),
            _ => exit_code::TOOL_FAILURE,
        }
    }
}

/// What was asked for the branch `name`.
struct Request {
    name: String,
    /// The full reference, or the commit, a new branch starts from.
    start: String,
    /// The local branch to record as its base.
    base: Option<String>,
    /// `--from` or `--base` was given: the base has to end up recorded.
    is_base_asked: bool,
}

struct StartPoint {
    reference: String,
    base: Option<String>,
}

/// Creates the worktree, or finds it again when the same request was already
/// served, and prints its path.
pub fn run_worktree_add(arguments: &WorktreeAddArguments) -> Result<u8, ToolError> {
    match add(arguments) {
        Ok(path) => {
            write_stdout(&format!("{}\n", path.display()))?;
            Ok(exit_code::SUCCESS)
        }
        Err(failure) => {
            eprintln!("ds: error: {failure}");
            Ok(failure.exit_code())
        }
    }
}

fn add(arguments: &WorktreeAddArguments) -> Result<PathBuf, AddFailure> {
    let deadline = Deadline::starting_now(WORKTREE_CREATE_BUDGET);
    validate_name(&arguments.name)?;
    let machine = Machine::from_process()?;
    let global = GlobalConfig::load(&machine.paths.config_file).map_err(ToolError::from)?;
    let directory = std::env::current_dir().map_err(ToolError::CurrentDirectory)?;
    let placement = place_worktree(&directory, &arguments.name, &global, deadline)?;
    let request = resolve_request(&placement.main_root, arguments, deadline)?;
    let path = add_under_lock(&placement, &request, &machine, deadline)?;
    register_worktree(&path, (&machine, &global), deadline);
    Ok(path)
}

fn resolve_request(
    main_root: &Path,
    arguments: &WorktreeAddArguments,
    deadline: Deadline,
) -> Result<Request, AddFailure> {
    let name = arguments.name.clone();
    if !is_branch_name(main_root, &name, Some(deadline))? {
        return Err(AddFailure::Creation(CreationFailure::InvalidName {
            name,
            reason: UNUSABLE_BRANCH_NAME,
        }));
    }
    let start = match &arguments.from {
        Some(from) => start_from_branch(main_root, (from, &name), deadline)?,
        None => start_from_main_checkout(main_root, deadline)?,
    };
    let base = match &arguments.base {
        Some(base) if branch_exists(main_root, base, Some(deadline))? => Some(base.clone()),
        Some(base) => return Err(Refusal::UnknownBase(base.clone()).into()),
        None => start.base,
    };
    if base.as_ref() == Some(&name) {
        return Err(Refusal::OwnBase(name).into());
    }
    if let (Some(from), None) = (&arguments.from, &base) {
        eprintln!(
            "ds: nothing is recorded as the base of {name}: {from} has no other local branch of the same name; pass --onto to ds worktree land"
        );
    }
    Ok(Request {
        name,
        start: start.reference,
        base,
        is_base_asked: arguments.from.is_some() || arguments.base.is_some(),
    })
}

fn start_from_main_checkout(
    main_root: &Path,
    deadline: Deadline,
) -> Result<StartPoint, AddFailure> {
    let checked_out = base_reference(main_root, Some(deadline)).map_err(CreationFailure::from)?;
    Ok(match checked_out {
        BaseReference::Branch(branch) => StartPoint {
            reference: format!("refs/heads/{branch}"),
            base: Some(branch),
        },
        BaseReference::Commit(commit) => StartPoint {
            reference: commit,
            base: None,
        },
    })
}

/// A local branch is its own base; an already fetched `origin/x` has the local
/// `x` as base, when there is one other than the new branch.
fn start_from_branch(
    main_root: &Path,
    (from, name): (&str, &str),
    deadline: Deadline,
) -> Result<StartPoint, AddFailure> {
    if branch_exists(main_root, from, Some(deadline))? {
        return Ok(StartPoint {
            reference: format!("refs/heads/{from}"),
            base: Some(from.to_owned()),
        });
    }
    let reference = format!("refs/remotes/{from}");
    if !reference_exists(main_root, &reference, Some(deadline))? {
        return Err(Refusal::UnknownStart(from.to_owned()).into());
    }
    let remotes = list_remotes(main_root)?;
    let base = match branch_of_remote_reference(&remotes, from) {
        Some(local) if local != name && branch_exists(main_root, local, Some(deadline))? => {
            Some(local.to_owned())
        }
        _ => None,
    };
    Ok(StartPoint { reference, base })
}

/// The `x` of `origin/x`, for one of the `remotes`.
fn branch_of_remote_reference<'a>(remotes: &[String], reference: &'a str) -> Option<&'a str> {
    remotes
        .iter()
        .find_map(|remote| reference.strip_prefix(remote.as_str())?.strip_prefix('/'))
}

fn add_under_lock(
    placement: &Placement,
    request: &Request,
    machine: &Machine,
    deadline: Deadline,
) -> Result<PathBuf, AddFailure> {
    let target = &placement.target;
    let key = WorktreeKey::of(target).ok_or_else(|| CreationFailure::NoLockKey(target.clone()))?;
    let state_directory = machine.paths.state_directory();
    let wait = lock_wait(deadline);
    let lock = WorktreeLock::acquire_within(state_directory, &key, wait, LockPurpose::Create)
        .map_err(CreationFailure::from)?;
    let Some(_lock) = lock else {
        return Err(CreationFailure::CreationInProgress(target.clone()).into());
    };
    let path = if std::fs::symlink_metadata(target).is_ok() {
        reuse_worktree(placement, request, deadline)?
    } else {
        let path = create(placement, request, deadline)?;
        session_leases::clear(state_directory, &key);
        path
    };
    kept_worktrees::forget(state_directory, &key);
    Ok(path)
}

fn reuse_worktree(
    placement: &Placement,
    request: &Request,
    deadline: Deadline,
) -> Result<PathBuf, AddFailure> {
    let path = reopen_worktree(&placement.target, &placement.main_root, deadline)?;
    if current_branch(&path)?.as_deref() != Some(request.name.as_str()) {
        return Err(Refusal::OtherBranch {
            path,
            name: request.name.clone(),
        }
        .into());
    }
    if !has_asked_base(&placement.main_root, request, deadline)? {
        record_base(&placement.main_root, request, deadline)?;
    }
    warn_if_start_is_missing(&placement.main_root, request, deadline);
    Ok(path)
}

fn create(
    placement: &Placement,
    request: &Request,
    deadline: Deadline,
) -> Result<PathBuf, AddFailure> {
    let main_root = &placement.main_root;
    let has_branch = branch_exists(main_root, &request.name, Some(deadline))?;
    let is_recorded = has_branch && has_asked_base(main_root, request, deadline)?;
    let start = (!has_branch).then_some(request.start.as_str());
    add_worktree(main_root, &placement.target, &request.name, start, deadline)?;
    if !is_recorded {
        record_base(main_root, request, deadline)?;
    }
    if has_branch {
        warn_if_start_is_missing(main_root, request, deadline);
    }
    Ok(canonical_path(&placement.target)?)
}

/// Whether the existing branch already has the asked base: `false` when its
/// missing base can be recorded, since it has no commit of its own. Refused
/// with any other base.
fn has_asked_base(
    main_root: &Path,
    request: &Request,
    deadline: Deadline,
) -> Result<bool, AddFailure> {
    let recorded = read_config(main_root, &base_config_key(&request.name))?;
    if recorded == request.base {
        return Ok(true);
    }
    if recorded.is_none() {
        let branch = format!("refs/heads/{}", request.name);
        let range = (request.start.as_str(), branch.as_str());
        if commits_between(main_root, range, Some(deadline))? == 0 {
            return Ok(false);
        }
    }
    Err(Refusal::OtherBase {
        name: request.name.clone(),
        recorded: describe_base(recorded.as_deref()),
        requested: describe_base(request.base.as_deref()),
    }
    .into())
}

/// With no base to compare, an existing branch of that name is accepted
/// whatever it holds: say so when it does not contain the asked start.
fn warn_if_start_is_missing(main_root: &Path, request: &Request, deadline: Deadline) {
    if !request.is_base_asked || request.base.is_some() {
        return;
    }
    let name = &request.name;
    let branch = format!("refs/heads/{name}");
    let range = (branch.as_str(), request.start.as_str());
    if let Ok(0) = commits_between(main_root, range, Some(deadline)) {
        return;
    }
    eprintln!(
        "ds: warning: reusing the existing branch {name}, which does not contain {}",
        request.start
    );
}

fn describe_base(base: Option<&str>) -> String {
    base.map_or_else(|| "no base".to_owned(), |base| format!("the base {base}"))
}

/// Writes the base in the git config. When it was asked for, failing is an
/// error: `ds worktree land` would have nowhere, or the wrong place, to go.
fn record_base(main_root: &Path, request: &Request, deadline: Deadline) -> Result<(), AddFailure> {
    let Some(base) = &request.base else {
        return Ok(());
    };
    let name = &request.name;
    let Err(source) = record_with_retries(main_root, (name, base), deadline) else {
        return Ok(());
    };
    if request.is_base_asked {
        return Err(AddFailure::BaseNotRecorded {
            base: base.clone(),
            name: name.clone(),
            source,
        });
    }
    eprintln!(
        "ds: warning: could not record {base} as the base of {name}: {source}; pass --onto {base} to ds worktree land"
    );
    Ok(())
}

fn record_with_retries(
    main_root: &Path,
    (name, base): (&str, &str),
    deadline: Deadline,
) -> Result<(), CheckoutError> {
    for _ in 1..RECORD_ATTEMPTS {
        if record_branch_base(main_root, (name, base), Some(deadline)).is_ok() {
            return Ok(());
        }
        thread::sleep(RECORD_RETRY_PAUSE);
    }
    record_branch_base(main_root, (name, base), Some(deadline))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_give_the_branch_when_the_reference_starts_with_a_remote() {
        let remotes = ["origin".to_owned(), "team/fork".to_owned()];

        assert_eq!(
            branch_of_remote_reference(&remotes, "origin/lot/x"),
            Some("lot/x")
        );
        assert_eq!(
            branch_of_remote_reference(&remotes, "team/fork/main"),
            Some("main")
        );
        assert_eq!(branch_of_remote_reference(&remotes, "originals/main"), None);
    }
}
