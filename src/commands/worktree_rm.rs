//! `ds worktree rm <name|path>`: removes a linked worktree and everything its
//! instance owns. It shows what would be lost first (processes, uncommitted
//! changes, commits found nowhere else, programs of other sessions in use) and
//! refuses a worktree with something to lose unless `--force` is given.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::gone_instance::is_gone;
use super::ls_projects::inventory_of;
use super::machine::{Machine, find_instance_by_name, locate_checkout};
use super::worktree_creation::{target_path, validate_name};
use super::worktree_removal::{
    PreparedRemoval, RemovalFailure, UnsavedWork, count_unsaved_work,
    describe_unsaved_work_needing, describe_use_needing, ensure_listed_and_unlocked,
    live_other_sessions, prepare_removal, remove_from_terminal,
};
use super::worktree_rm_gone::run_gone_removal;
use super::worktree_rm_json::run_worktree_rm_json;
use super::worktree_rm_leftover::run_leftover_removal;
use crate::checkout::CheckoutError;
use crate::cli::args::WorktreeRmArguments;
use crate::cli::confirm::{ConfirmationPolicy, can_ask, exit_code_unless_confirmed};
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::error::ToolError;
use crate::global_config::{GlobalConfig, home_from_environment};
use crate::instance_processes::{
    ProcessReport, ProcessSummary, Requester, SystemProcesses, find_foreign_processes,
    find_instance_processes, join_summaries,
};
use crate::inventory::{CheckoutKind, checkout_id};
use crate::kept_worktrees::{self, KeptWorktree};
use crate::paths::DevslotPaths;
use crate::registry::record::{InstanceRecord, Registry};
use crate::session_leases::{self, SessionLease, join_descriptions};
use crate::session_records::visible;
use crate::worktree_identity::WorktreeIdentity;
use crate::worktree_lock::{LockPurpose, WorktreeKey, WorktreeLock};

const COMMAND_NAME: &str = "ds worktree rm";
const NOTHING: &str = "none";
const DETACHED_HEAD_LABEL: &str = "none (detached HEAD)";
const NOT_REGISTERED: &str = "not registered";
/// How long `ds worktree rm` waits for another creation or removal of the
/// worktree, once the person has confirmed.
const LOCK_WAIT: Duration = Duration::from_secs(10);
const FORCE_OPTION: &str = "--force";
const FORCE_AND_YES_OPTIONS: &str = "--force --yes";
const IGNORED_FILES_WARNING: &str =
    "ignored files (.env, local databases, uploads) are deleted too";

/// Where the argument pointed, or why it pointed nowhere.
pub(super) enum Resolution {
    Found(Target),
    /// The folder is gone and the registry holds an instance there.
    Gone(Box<InstanceRecord>),
    Refused(u8),
    /// A folder of the worktrees root that git does not know, with the
    /// identifier it was asked by.
    Leftover(PathBuf, String),
}

#[derive(Clone)]
pub(super) struct Target {
    pub path: PathBuf,
    pub repository_main_root: Option<PathBuf>,
}

/// What `ds worktree rm` shows before it acts.
#[derive(Debug, PartialEq, Eq)]
struct Preview {
    path: PathBuf,
    branch: Option<String>,
    instance_name: Option<String>,
    processes: ProcessReport,
    in_use: Vec<ProcessSummary>,
    sessions: Vec<SessionLease>,
    uncommitted_changes: usize,
    unreachable_commits: usize,
    kept: Option<KeptWorktree>,
}

/// What `ds worktree rm` keeps from the preview to act on once confirmed.
struct Previewed {
    target: Target,
    key: WorktreeKey,
    identity: WorktreeIdentity,
    state_directory: PathBuf,
}

/// Resolves the argument, shows the preview, asks, then removes the worktree.
pub fn run_worktree_rm(arguments: &WorktreeRmArguments) -> Result<u8, ToolError> {
    if let Some(code) = refuse_unusable_json(arguments) {
        return Ok(code);
    }
    let target = match resolve_argument(arguments)? {
        Resolution::Found(target) => target,
        Resolution::Gone(instance) => return run_gone_removal(arguments, &instance),
        Resolution::Refused(code) => return Ok(code),
        Resolution::Leftover(path, id) => return run_leftover_removal(arguments, &path, &id),
    };
    let paths = DevslotPaths::from_process()?;
    if arguments.json {
        return run_worktree_rm_json(arguments, &target, paths.state_directory());
    }
    let prepared = match prepare_checked(target.clone()) {
        Ok(prepared) => prepared,
        Err(failure) => return Ok(refuse(&failure)),
    };
    let Some(key) = WorktreeKey::of(&prepared.removal.path) else {
        eprintln!(
            "ds: error: cannot lock {}: its parent folder cannot be resolved",
            prepared.removal.path.display()
        );
        return Ok(exit_code::ERROR);
    };
    let previewed = Previewed {
        identity: identity_of(&prepared.removal.path)?,
        state_directory: paths.state_directory().to_path_buf(),
        target,
        key,
    };
    let kept = kept_worktrees::read(&previewed.state_directory, &previewed.key);
    let preview = build_preview(&prepared, &previewed, kept)?;
    write_stdout(&render_preview(&preview))?;
    if arguments.dry_run {
        return Ok(exit_code::SUCCESS);
    }
    let options = options_to_pass(arguments.yes, can_ask());
    if let Some(code) = refusal_without_force(&preview, arguments.force, options) {
        return Ok(code);
    }
    let prompt = confirmation_prompt(&preview);
    let policy = ConfirmationPolicy::from(arguments.yes);
    if let Some(code) = exit_code_unless_confirmed(COMMAND_NAME, policy, &prompt) {
        return Ok(code);
    }
    remove_under_lock(&previewed, &preview, arguments.force)
}

/// `--json` never asks a question: it needs `--yes` to remove or `--dry-run`
/// to look.
fn refuse_unusable_json(arguments: &WorktreeRmArguments) -> Option<u8> {
    if !arguments.json || arguments.yes || arguments.dry_run {
        return None;
    }
    eprintln!(
        "ds: error: --json never asks a question: pass --dry-run to preview or --yes to remove"
    );
    Some(exit_code::USAGE)
}

pub(super) fn identity_of(path: &Path) -> Result<WorktreeIdentity, CheckoutError> {
    WorktreeIdentity::of(path).map_err(|source| CheckoutError::Resolve {
        path: path.to_path_buf(),
        source,
    })
}

/// Takes the lock of the worktree after the confirmation (a person deciding
/// must not block a creation of that name), checks that it is still the
/// worktree that was shown, and removes it.
fn remove_under_lock(
    previewed: &Previewed,
    preview: &Preview,
    is_forced: bool,
) -> Result<u8, ToolError> {
    let lock = WorktreeLock::acquire_within(
        &previewed.state_directory,
        &previewed.key,
        LOCK_WAIT,
        LockPurpose::Remove,
    )?;
    let Some(_lock) = lock else {
        return Ok(refuse(&RemovalFailure::Busy(preview.path.clone())));
    };
    let prepared = match prepare_unchanged(previewed) {
        Ok(prepared) => prepared,
        Err(failure) => return Ok(refuse(&failure)),
    };
    match remove_from_terminal(
        &prepared,
        is_forced,
        shown_work(preview),
        &previewed.state_directory,
    ) {
        Ok(()) => {
            kept_worktrees::forget(&previewed.state_directory, &previewed.key);
            session_leases::clear(&previewed.state_directory, &previewed.key);
            eprintln!("ds: removed {}", preview.path.display());
            Ok(exit_code::SUCCESS)
        }
        Err(failure) => Ok(refuse(&failure)),
    }
}

fn prepare_unchanged(previewed: &Previewed) -> Result<PreparedRemoval, RemovalFailure> {
    ensure_unchanged(&previewed.target.path, &previewed.identity)?;
    prepare_checked(previewed.target.clone())
}

/// Fails unless the folder at `path` is the one that was shown.
pub(super) fn ensure_unchanged(
    path: &Path,
    previewed: &WorktreeIdentity,
) -> Result<(), RemovalFailure> {
    let is_unchanged =
        WorktreeIdentity::of(path).is_ok_and(|current| current.is_same_folder_as(previewed));
    if is_unchanged {
        return Ok(());
    }
    Err(RemovalFailure::ChangedSincePreview(path.to_path_buf()))
}

pub(super) fn refuse(failure: &RemovalFailure) -> u8 {
    failure.announce();
    failure.exit_code()
}

pub(super) fn prepare_checked(target: Target) -> Result<PreparedRemoval, RemovalFailure> {
    let prepared = prepare_removal(target.path)?;
    ensure_belongs_to(&prepared, target.repository_main_root.as_deref())?;
    ensure_listed_and_unlocked(&prepared.removal)?;
    Ok(prepared)
}

pub(super) fn ensure_belongs_to(
    prepared: &PreparedRemoval,
    repository_main_root: Option<&Path>,
) -> Result<(), RemovalFailure> {
    let Some(expected) = repository_main_root else {
        return Ok(());
    };
    if prepared.removal.main_root == expected {
        return Ok(());
    }
    Err(RemovalFailure::NotLinkedWorktree(
        prepared.removal.path.clone(),
    ))
}

fn resolve_argument(arguments: &WorktreeRmArguments) -> Result<Resolution, ToolError> {
    if let Some(name) = &arguments.instance {
        return resolve_instance(name);
    }
    if let Some(id) = &arguments.id {
        return resolve_checkout_id(id);
    }
    let argument = arguments.target.as_deref().unwrap_or_default();
    resolve_target(argument)
}

/// The folder that has the identifier `id` in the inventory, read again now:
/// only a worktree or a leftover is removed.
fn resolve_checkout_id(id: &str) -> Result<Resolution, ToolError> {
    let machine = Machine::from_process()?;
    let registry = machine.store.read()?;
    let global = GlobalConfig::load(&machine.paths.config_file)?;
    let worktrees_root = global.worktrees_root(home_from_environment().as_deref());
    let inventory = inventory_of(&registry, worktrees_root.as_deref());
    let found = inventory
        .projects
        .iter()
        .flat_map(|project| &project.checkouts)
        .find(|checkout| checkout_id(&checkout.path) == id);
    let Some(checkout) = found else {
        eprintln!("ds: error: no folder has the identifier {id}; nothing was removed");
        return Ok(Resolution::Refused(exit_code::UNKNOWN_INSTANCE));
    };
    let path = checkout.path.as_path();
    match checkout.kind {
        CheckoutKind::Worktree => resolve_listed_worktree(path),
        CheckoutKind::Leftover => Ok(Resolution::Leftover(path.to_path_buf(), id.to_owned())),
        CheckoutKind::Clone => Ok(refuse_kind(path, "a clone: devslot never removes one")),
        CheckoutKind::BrokenLink => Ok(refuse_kind(
            path,
            "behind a broken link: repair it first (git worktree repair)",
        )),
    }
}

fn refuse_kind(path: &Path, what: &str) -> Resolution {
    eprintln!(
        "ds: error: {} is {what}; nothing was removed",
        visible(&path.display().to_string())
    );
    Resolution::Refused(exit_code::ERROR)
}

/// The listed folder itself, never what a link that replaced it points to.
fn resolve_listed_worktree(listed: &Path) -> Result<Resolution, ToolError> {
    let resolution = resolve_path(listed, None)?;
    match &resolution {
        Resolution::Found(target) if target.path != listed => Ok(refuse_kind(
            listed,
            "a link to another folder than the one listed",
        )),
        _ => Ok(resolution),
    }
}

/// The worktree of the registered instance `name`, from any folder.
fn resolve_instance(name: &str) -> Result<Resolution, ToolError> {
    let machine = Machine::from_process()?;
    let registry = machine.store.read()?;
    match find_instance_by_name(&registry, name) {
        Ok(record) => resolve_registered(&registry, &record),
        Err(code) => Ok(Resolution::Refused(code)),
    }
}

/// The folder of `record`, refused when the instance registered at its
/// canonical path is another one (a symlink replaced the folder).
fn resolve_registered(
    registry: &Registry,
    record: &InstanceRecord,
) -> Result<Resolution, ToolError> {
    let resolution = resolve_path(&record.path, None)?;
    let Resolution::Found(target) = &resolution else {
        return Ok(resolution);
    };
    let owner = registry.find(&target.path).map(|found| found.name.as_str());
    if owner == Some(record.name.as_str()) {
        return Ok(resolution);
    }
    eprintln!(
        "ds: error: {} is not the folder of the instance {}; nothing was removed",
        target.path.display(),
        record.name
    );
    Ok(Resolution::Refused(exit_code::ERROR))
}

fn resolve_target(argument: &str) -> Result<Resolution, ToolError> {
    if is_path_argument(argument) {
        return resolve_path(Path::new(argument), None);
    }
    resolve_name(argument)
}

/// Whether `argument` is a path: it holds a `/` or starts with `.`.
fn is_path_argument(argument: &str) -> bool {
    argument.contains('/') || argument.starts_with('.')
}

fn resolve_name(name: &str) -> Result<Resolution, ToolError> {
    if let Err(failure) = validate_name(name) {
        eprintln!("ds: error: {failure}");
        return Ok(Resolution::Refused(exit_code::USAGE));
    }
    let checkout = locate_checkout()?;
    if !checkout.is_git {
        eprintln!(
            "ds: error: {} is not inside a git repository",
            checkout.root.display()
        );
        return Ok(Resolution::Refused(exit_code::ERROR));
    }
    let machine = Machine::from_process()?;
    let global = GlobalConfig::load(&machine.paths.config_file)?;
    let path = match target_path(&checkout, &global, name) {
        Ok(path) => path,
        Err(failure) => {
            eprintln!("ds: error: {failure}");
            return Ok(Resolution::Refused(failure.exit_code()));
        }
    };
    let main_root = checkout.main_root.unwrap_or(checkout.root);
    resolve_path(&path, Some(main_root))
}

fn resolve_path(
    path: &Path,
    repository_main_root: Option<PathBuf>,
) -> Result<Resolution, ToolError> {
    match path.canonicalize() {
        Ok(path) => Ok(Resolution::Found(Target {
            path,
            repository_main_root,
        })),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            if let Some(instance) = gone_instance_at(path)? {
                return Ok(Resolution::Gone(Box::new(instance)));
            }
            eprintln!(
                "ds: error: {} does not exist; nothing was removed",
                path.display()
            );
            Ok(Resolution::Refused(exit_code::ERROR))
        }
        Err(source) => Err(CheckoutError::Resolve {
            path: path.to_path_buf(),
            source,
        }
        .into()),
    }
}

/// The instance registered at `path` when nothing exists there any more; a
/// dangling symlink is still something.
fn gone_instance_at(path: &Path) -> Result<Option<InstanceRecord>, ToolError> {
    if !is_gone(path) {
        return Ok(None);
    }
    let machine = Machine::from_process()?;
    Ok(machine.store.read()?.find(path).cloned())
}

fn build_preview(
    prepared: &PreparedRemoval,
    previewed: &Previewed,
    kept: Option<KeptWorktree>,
) -> Result<Preview, ToolError> {
    let removal = &prepared.removal;
    let scope = prepared.scope();
    let work = count_unsaved_work(removal)?;
    Ok(Preview {
        path: removal.path.clone(),
        branch: removal.branch.clone(),
        instance_name: scope.as_ref().map(|scope| scope.name.clone()),
        processes: find_instance_processes(&removal.path, scope.as_ref()),
        in_use: find_foreign_processes(&removal.path, scope.as_ref(), Requester::Terminal),
        sessions: live_other_sessions(
            &previewed.state_directory,
            &previewed.key,
            &SystemProcesses,
            Requester::Terminal,
        ),
        uncommitted_changes: work.uncommitted_changes,
        unreachable_commits: work.unreachable_commits,
        kept,
    })
}

fn shown_work(preview: &Preview) -> UnsavedWork {
    UnsavedWork {
        uncommitted_changes: preview.uncommitted_changes,
        unreachable_commits: preview.unreachable_commits,
    }
}

fn render_preview(preview: &Preview) -> String {
    let branch = preview.branch.as_deref().unwrap_or(DETACHED_HEAD_LABEL);
    let instance = preview.instance_name.as_deref().unwrap_or(NOT_REGISTERED);
    format!(
        "worktree:             {}\nbranch:               {branch}\ninstance:             {instance}\nprocesses to stop:    {}\nother processes here: {} (left running)\n{}{}uncommitted changes:  {}\ncommits found nowhere else: {}\n{IGNORED_FILES_WARNING}\n",
        preview.path.display(),
        listed_or_none(&preview.processes.targets),
        listed_or_none(&preview.processes.others),
        in_use_line(&preview.in_use, &preview.sessions),
        kept_line(preview.kept.as_ref()),
        preview.uncommitted_changes,
        preview.unreachable_commits,
    )
}

fn in_use_line(in_use: &[ProcessSummary], sessions: &[SessionLease]) -> String {
    let users: Vec<String> = [join_summaries(in_use), join_descriptions(sessions)]
        .into_iter()
        .filter(|list| !list.is_empty())
        .collect();
    if users.is_empty() {
        return String::new();
    }
    format!(
        "In use (blocks removal without --force): {}\n",
        users.join(", ")
    )
}

fn kept_line(kept: Option<&KeptWorktree>) -> String {
    let Some(kept) = kept else {
        return String::new();
    };
    format!(
        "Claude Code asked to remove it on {}: {}\n",
        kept.date, kept.reason
    )
}

fn listed_or_none(summaries: &[ProcessSummary]) -> String {
    if summaries.is_empty() {
        return NOTHING.to_owned();
    }
    join_summaries(summaries)
}

/// What a refusal for lack of `--force` tells the person to pass: without a
/// terminal and without `--yes`, the confirmation would refuse next, so both.
fn options_to_pass(is_yes_given: bool, can_ask: bool) -> &'static str {
    if is_yes_given || can_ask {
        return FORCE_OPTION;
    }
    FORCE_AND_YES_OPTIONS
}

fn refusal_without_force(preview: &Preview, is_forced: bool, options: &str) -> Option<u8> {
    if is_forced {
        return None;
    }
    let reasons: Vec<String> = [
        in_use_reason(preview, options),
        unsaved_work_reason(preview, options),
    ]
    .into_iter()
    .flatten()
    .collect();
    if reasons.is_empty() {
        return None;
    }
    for reason in reasons {
        eprintln!("ds: error: {reason}");
    }
    Some(exit_code::ERROR)
}

fn in_use_reason(preview: &Preview, options: &str) -> Option<String> {
    if preview.in_use.is_empty() && preview.sessions.is_empty() {
        return None;
    }
    Some(describe_use_needing(
        &preview.path,
        &preview.in_use,
        &preview.sessions,
        options,
    ))
}

fn unsaved_work_reason(preview: &Preview, options: &str) -> Option<String> {
    let work = shown_work(preview);
    if work.is_empty() {
        return None;
    }
    Some(describe_unsaved_work_needing(&preview.path, &work, options))
}

fn confirmation_prompt(preview: &Preview) -> String {
    match &preview.instance_name {
        Some(name) => format!(
            "Stop its processes, delete the containers and volumes of {name} and remove {}? [y/N] ",
            preview.path.display()
        ),
        None => format!("Remove {}? [y/N] ", preview.path.display()),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::instance_processes::SessionProcess;
    use crate::kept_worktrees::KeptCode;

    fn preview() -> Preview {
        Preview {
            path: PathBuf::from("/wt/app/feat"),
            branch: Some("feat".to_owned()),
            instance_name: Some("app-feat-3f2a".to_owned()),
            processes: ProcessReport {
                targets: vec![ProcessSummary {
                    pid: 10,
                    comm: "node".to_owned(),
                }],
                others: vec![ProcessSummary {
                    pid: 11,
                    comm: "tmux".to_owned(),
                }],
            },
            in_use: Vec::new(),
            sessions: Vec::new(),
            uncommitted_changes: 0,
            unreachable_commits: 0,
            kept: None,
        }
    }

    fn in_use_by_claude() -> Preview {
        let mut busy = preview();
        busy.in_use = vec![ProcessSummary {
            pid: 1234,
            comm: "claude".to_owned(),
        }];
        busy
    }

    #[test]
    fn should_tell_a_path_from_a_name_by_a_slash_or_a_leading_dot() {
        assert!(is_path_argument("./feat"));
        assert!(is_path_argument("../feat"));
        assert!(is_path_argument("a/b"));
        assert!(is_path_argument(".hidden"));
        assert!(!is_path_argument("feat-x"));
    }

    #[test]
    fn should_show_everything_that_would_be_lost_before_acting() {
        let text = render_preview(&preview());

        assert!(text.contains("/wt/app/feat"));
        assert!(text.contains("branch:               feat"));
        assert!(text.contains("app-feat-3f2a"));
        assert!(text.contains("processes to stop:    10 (node)"));
        assert!(text.contains("other processes here: 11 (tmux) (left running)"));
        assert!(text.contains("uncommitted changes:  0"));
        assert!(text.contains("commits found nowhere else: 0"));
        assert!(text.ends_with("ignored files (.env, local databases, uploads) are deleted too\n"));
    }

    #[test]
    fn should_say_so_when_there_is_no_instance_no_branch_and_no_process() {
        let mut bare = preview();
        bare.branch = None;
        bare.instance_name = None;
        bare.processes = ProcessReport::default();

        let text = render_preview(&bare);

        assert!(text.contains("none (detached HEAD)"));
        assert!(text.contains("not registered"));
        assert!(text.contains("processes to stop:    none"));
    }

    #[test]
    fn should_require_force_when_there_are_changes_or_lost_commits() {
        let mut dirty = preview();
        dirty.uncommitted_changes = 2;
        let mut ahead = preview();
        ahead.unreachable_commits = 1;

        assert_eq!(
            refusal_without_force(&dirty, false, FORCE_OPTION),
            Some(exit_code::ERROR)
        );
        assert_eq!(
            refusal_without_force(&ahead, false, FORCE_OPTION),
            Some(exit_code::ERROR)
        );
        assert_eq!(refusal_without_force(&dirty, true, FORCE_OPTION), None);
        assert_eq!(refusal_without_force(&preview(), false, FORCE_OPTION), None);
    }

    #[test]
    fn should_name_the_instance_in_the_question_when_one_is_registered() {
        assert!(confirmation_prompt(&preview()).contains("app-feat-3f2a"));
    }

    #[test]
    fn should_show_what_is_in_use_and_that_it_blocks_without_force() {
        let text = render_preview(&in_use_by_claude());

        assert!(text.contains("In use (blocks removal without --force): 1234 (claude)\n"));
        assert!(!render_preview(&preview()).contains("In use"));
    }

    #[test]
    fn should_require_force_when_a_process_is_in_use() {
        assert_eq!(
            refusal_without_force(&in_use_by_claude(), false, FORCE_OPTION),
            Some(exit_code::ERROR)
        );
        assert_eq!(
            refusal_without_force(&in_use_by_claude(), true, FORCE_OPTION),
            None
        );
    }

    fn held_by_session(session_id: Option<&str>) -> Preview {
        let mut busy = preview();
        busy.sessions = vec![SessionLease {
            session: SessionProcess {
                pid: 77,
                start_time: 5,
            },
            session_id: session_id.map(str::to_owned),
        }];
        busy
    }

    #[test]
    fn should_list_the_session_on_the_in_use_line_when_only_a_session_holds_the_worktree() {
        let text = render_preview(&held_by_session(Some("abc-1")));

        assert!(text.contains("In use (blocks removal without --force): session abc-1\n"));
    }

    #[test]
    fn should_list_processes_then_sessions_on_the_in_use_line_when_both_hold_the_worktree() {
        let mut both = held_by_session(None);
        both.in_use = in_use_by_claude().in_use;

        let text = render_preview(&both);

        assert!(
            text.contains("In use (blocks removal without --force): 1234 (claude), claude 77\n")
        );
    }

    #[test]
    fn should_refuse_without_force_when_a_session_holds_the_worktree() {
        let held = held_by_session(Some("abc-1"));

        assert_eq!(
            refusal_without_force(&held, false, FORCE_OPTION),
            Some(exit_code::ERROR)
        );
        assert_eq!(refusal_without_force(&held, true, FORCE_OPTION), None);
    }

    #[test]
    fn should_name_the_session_in_the_reason_when_a_session_holds_the_worktree() {
        let reason = in_use_reason(&held_by_session(Some("abc-1")), FORCE_OPTION).unwrap();

        assert!(reason.starts_with(
            "another Claude Code session still uses /wt/app/feat (session abc-1): close it."
        ));
    }

    #[test]
    fn should_not_send_the_person_to_a_terminal_when_it_refuses_from_one() {
        let mut busy = held_by_session(Some("abc-1"));
        busy.uncommitted_changes = 1;

        let reasons = [
            in_use_reason(&busy, FORCE_OPTION).unwrap(),
            unsaved_work_reason(&busy, FORCE_OPTION).unwrap(),
        ];

        for reason in reasons {
            assert!(!reason.contains("from a terminal"));
            assert!(!reason.contains("delete the worktree again"));
        }
    }

    #[test]
    fn should_say_when_claude_code_asked_to_remove_the_worktree() {
        let mut kept = preview();
        kept.kept = Some(KeptWorktree {
            path: PathBuf::from("/wt/app/feat"),
            code: KeptCode::Process,
            reason: "in use by 12 (node)".to_owned(),
            date: "2026-11-16".to_owned(),
            commit: None,
        });

        let text = render_preview(&kept);

        assert!(
            text.contains("Claude Code asked to remove it on 2026-11-16: in use by 12 (node)\n")
        );
        assert!(!render_preview(&preview()).contains("Claude Code asked"));
    }

    fn worktree_at(path: &Path) {
        std::fs::create_dir_all(path).unwrap();
        std::fs::write(path.join(".git"), "gitdir: x").unwrap();
    }

    #[test]
    fn should_accept_the_folder_that_was_shown() {
        let directory = tempfile::tempdir().unwrap();
        worktree_at(directory.path());
        let shown = WorktreeIdentity::of(directory.path()).unwrap();

        assert!(ensure_unchanged(directory.path(), &shown).is_ok());
    }

    #[test]
    fn should_refuse_when_another_folder_took_the_place_of_the_one_shown() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("feat");
        worktree_at(&path);
        let shown = WorktreeIdentity::of(&path).unwrap();
        std::fs::rename(&path, directory.path().join("feat-old")).unwrap();
        worktree_at(&path);

        let result = ensure_unchanged(&path, &shown);

        assert!(matches!(
            result,
            Err(RemovalFailure::ChangedSincePreview(_))
        ));
    }

    #[test]
    fn should_refuse_when_the_folder_that_was_shown_is_gone() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("feat");
        worktree_at(&path);
        let shown = WorktreeIdentity::of(&path).unwrap();
        std::fs::remove_dir_all(&path).unwrap();

        let result = ensure_unchanged(&path, &shown);

        assert!(matches!(
            result,
            Err(RemovalFailure::ChangedSincePreview(_))
        ));
    }

    #[test]
    fn should_name_the_other_claude_session_when_it_is_what_blocks() {
        let reason = in_use_reason(&in_use_by_claude(), FORCE_OPTION).unwrap();

        assert!(
            reason
                .starts_with("another Claude Code session still uses /wt/app/feat (1234 (claude))")
        );
        assert!(reason.ends_with("pass --force to delete it anyway"));
    }

    fn dirty_preview() -> Preview {
        let mut dirty = preview();
        dirty.uncommitted_changes = 2;
        dirty
    }

    #[test]
    fn should_name_force_and_yes_in_the_in_use_reason_when_yes_is_missing_without_a_terminal() {
        let options = options_to_pass(false, false);

        let reason = in_use_reason(&in_use_by_claude(), options).unwrap();

        assert!(reason.contains("pass --force --yes to delete it anyway"));
    }

    #[test]
    fn should_name_force_and_yes_in_the_unsaved_work_reason_when_yes_is_missing_without_a_terminal()
    {
        let options = options_to_pass(false, false);

        let reason = unsaved_work_reason(&dirty_preview(), options).unwrap();

        assert!(reason.contains("pass --force --yes to delete it anyway"));
    }

    #[test]
    fn should_name_only_force_in_the_reasons_when_a_terminal_can_ask() {
        let options = options_to_pass(false, true);

        let in_use = in_use_reason(&in_use_by_claude(), options).unwrap();
        let unsaved = unsaved_work_reason(&dirty_preview(), options).unwrap();

        assert!(in_use.contains("pass --force to delete it anyway"));
        assert!(unsaved.contains("pass --force to delete it anyway"));
    }

    #[test]
    fn should_name_only_force_in_the_reasons_when_yes_is_given_without_a_terminal() {
        let options = options_to_pass(true, false);

        let in_use = in_use_reason(&in_use_by_claude(), options).unwrap();
        let unsaved = unsaved_work_reason(&dirty_preview(), options).unwrap();

        assert!(in_use.contains("pass --force to delete it anyway"));
        assert!(unsaved.contains("pass --force to delete it anyway"));
    }
}
