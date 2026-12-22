//! The JSON of `ds worktree rm --json`: the preview (`--dry-run`) and the
//! outcome (`--yes`). Contract version 1, written in `docs/spec.md`.

use std::fmt::Write as _;
use std::path::Path;

use serde::Serialize;
use sha2::{Digest, Sha256};

use super::gone_instance::{AppRemain, RemainingDatabase, Remains};
use super::worktree_removal::RemovalFailure;
use crate::cli::exit_code;
use crate::instance_processes::{ProcessSummary, SessionProcess};
use crate::kept_worktrees::{KeptCode, KeptWorktree};
use crate::report::FolderState;
use crate::session_leases::SessionLease;
use crate::session_records::SessionRecord;
use crate::session_records::visible;

/// The version of the JSON this module writes.
pub const REPORT_VERSION: u8 = 1;
const DIGEST_BYTES: usize = 8;
const DIGEST_FIELD_SEPARATOR: u8 = 0;

/// Something that stops the removal without `--force`. `code` is the word of
/// the closed vocabulary of `ds ls --json` (`kept_worktrees[].code`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum Blocker {
    /// Lines of `git status --porcelain`.
    UncommittedChanges { count: usize },
    /// Commits found nowhere else.
    UnreachableCommits { count: usize },
    /// A Claude Code session uses the worktree.
    Session {
        id: Option<String>,
        title: Option<String>,
    },
    /// A program of somebody else runs in the worktree.
    Process { pid: i32, comm: String },
    /// Git locked the worktree.
    Locked,
    /// The folder is the main checkout, not a linked worktree.
    MainCheckout,
    /// Git failed or ran out of budget: what the worktree holds is unknown.
    Unexamined,
    /// A leftover holds files git cannot check: only a terminal deletes them.
    HoldsFiles { count: usize },
    /// A repository lives below the leftover.
    NestedRepository { path: String },
    /// Something is mounted in the leftover.
    MountPoint { path: String },
    /// An entry of the leftover belongs to another user.
    ForeignOwner { path: String },
    /// An instance is registered below the leftover.
    HoldsInstance { name: String },
}

impl Blocker {
    /// The word of the blocker in the vocabulary of `ds ls --json`.
    pub const fn code(&self) -> KeptCode {
        match self {
            Self::UncommittedChanges { .. } => KeptCode::UncommittedChanges,
            Self::UnreachableCommits { .. } => KeptCode::UnreachableCommits,
            Self::Session { .. } => KeptCode::Session,
            Self::Process { .. } => KeptCode::Process,
            Self::Locked => KeptCode::Locked,
            Self::MainCheckout => KeptCode::MainCheckout,
            Self::Unexamined => KeptCode::Unexamined,
            Self::HoldsFiles { .. } => KeptCode::UnsavedWork,
            Self::NestedRepository { .. }
            | Self::MountPoint { .. }
            | Self::ForeignOwner { .. }
            | Self::HoldsInstance { .. } => KeptCode::Other,
        }
    }

    /// The blocker in a few words, for the `message` of a refusal.
    pub fn describe(&self) -> String {
        match self {
            Self::UncommittedChanges { count } => format!("{count} uncommitted change(s)"),
            Self::UnreachableCommits { count } => format!("{count} commit(s) found nowhere else"),
            Self::Session { id: Some(id), .. } => format!("session {id} uses it"),
            Self::Session { id: None, .. } => "a Claude Code session uses it".to_owned(),
            Self::Process { pid, comm } => format!("{pid} ({comm}) runs in it"),
            Self::Locked => "git locked it".to_owned(),
            Self::MainCheckout => "it is not a linked worktree".to_owned(),
            Self::Unexamined => "what it holds could not be examined".to_owned(),
            Self::HoldsFiles { count } => format!("it holds {count} file(s) git cannot check"),
            Self::NestedRepository { path } => format!("{} holds a git repository", visible(path)),
            Self::MountPoint { path } => format!("something is mounted on {}", visible(path)),
            Self::ForeignOwner { path } => format!("{} belongs to another user", visible(path)),
            Self::HoldsInstance { name } => format!("the instance {name} is registered in it"),
        }
    }
}

/// What a worktree holds, as the blockers of its removal.
pub struct Findings<'a> {
    /// Lines of `git status --porcelain`, `None` when git could not tell.
    pub uncommitted_changes: Option<usize>,
    /// Commits found nowhere else, `None` when git could not tell.
    pub unreachable_commits: Option<usize>,
    /// Sessions that hold the worktree.
    pub sessions: &'a [SessionLease],
    /// What the `SessionStart` hook recorded, to name the sessions.
    pub records: &'a [SessionRecord],
    /// Programs of somebody else that run in it.
    pub in_use: &'a [ProcessSummary],
    /// Whether git locked it.
    pub is_locked: bool,
    /// Whether it is the main checkout.
    pub is_main_checkout: bool,
    /// Whether git could not list or examine it.
    pub is_unexamined: bool,
}

/// The blockers of `findings`, in the order of the contract.
pub fn blockers_of(findings: &Findings) -> Vec<Blocker> {
    let mut blockers = Vec::new();
    let is_unexamined = findings.is_unexamined
        || findings.uncommitted_changes.is_none()
        || findings.unreachable_commits.is_none();
    if let Some(count) = findings.uncommitted_changes.filter(|count| *count > 0) {
        blockers.push(Blocker::UncommittedChanges { count });
    }
    if let Some(count) = findings.unreachable_commits.filter(|count| *count > 0) {
        blockers.push(Blocker::UnreachableCommits { count });
    }
    blockers.extend(
        findings
            .sessions
            .iter()
            .map(|lease| session_blocker(lease, findings.records)),
    );
    blockers.extend(findings.in_use.iter().map(|process| Blocker::Process {
        pid: process.pid,
        comm: process.comm.clone(),
    }));
    if findings.is_locked {
        blockers.push(Blocker::Locked);
    }
    if findings.is_main_checkout {
        blockers.push(Blocker::MainCheckout);
    }
    if is_unexamined {
        blockers.push(Blocker::Unexamined);
    }
    blockers
}

/// The blocker of a live session, named after what `records` know of it.
pub fn session_blocker(lease: &SessionLease, records: &[SessionRecord]) -> Blocker {
    let record = records
        .iter()
        .find(|record| same_session(record.session, lease.session));
    Blocker::Session {
        id: lease
            .session_id
            .clone()
            .or_else(|| record.and_then(|record| record.id.clone())),
        title: record.and_then(|record| record.title.clone()),
    }
}

fn same_session(first: SessionProcess, second: SessionProcess) -> bool {
    first.pid == second.pid && first.start_time == second.start_time
}

/// A process the removal stops or leaves running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReportedProcess {
    pub pid: i32,
    pub comm: String,
}

impl From<&ProcessSummary> for ReportedProcess {
    fn from(process: &ProcessSummary) -> Self {
        Self {
            pid: process.pid,
            comm: process.comm.clone(),
        }
    }
}

/// A database of a shared server that the removal drops. Filled only for a
/// gone folder: the preview of an existing worktree leaves it empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SharedDatabase {
    pub server: String,
    pub database: String,
}

impl From<RemainingDatabase> for SharedDatabase {
    fn from(database: RemainingDatabase) -> Self {
        Self {
            server: database.server,
            database: database.database,
        }
    }
}

/// What a gone instance left behind, besides its shared databases.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemainsReport {
    pub containers: Vec<String>,
    pub volumes: Vec<String>,
    pub app: Option<AppRemain>,
}

impl From<Remains> for RemainsReport {
    fn from(remains: Remains) -> Self {
        Self {
            containers: remains.containers,
            volumes: remains.volumes,
            app: remains.app,
        }
    }
}

/// The branch of the worktree and what the removal does with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BranchReport {
    pub name: String,
    pub will_be_deleted: bool,
}

/// Why `ds worktree rm` was asked to remove it earlier, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeptReport {
    pub code: &'static str,
    pub date: String,
}

impl From<&KeptWorktree> for KeptReport {
    fn from(kept: &KeptWorktree) -> Self {
        Self {
            code: kept.code.word(),
            date: kept.date.clone(),
        }
    }
}

/// `ds worktree rm --dry-run --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreviewReport {
    pub version: u8,
    pub path: String,
    pub folder: FolderState,
    pub instance: Option<String>,
    pub branch: Option<BranchReport>,
    pub removable: bool,
    pub blockers: Vec<Blocker>,
    pub digest: String,
    pub will_stop: Vec<ReportedProcess>,
    pub left_running: Vec<ReportedProcess>,
    pub deletes_ignored_files: bool,
    pub shared_databases: Vec<SharedDatabase>,
    /// Only for a gone folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remains: Option<RemainsReport>,
    /// Only for a leftover without any file: how many folders go.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty_folders: Option<usize>,
    pub kept: Option<KeptReport>,
}

/// What the removal does, which `--expect` pins to the preview: the identity
/// of the folder and the effects of the deletion.
pub struct DigestInput<'a> {
    pub path: &'a Path,
    pub identity: &'a str,
    pub git_folder: &'a str,
    pub branch: Option<&'a BranchReport>,
    pub will_stop: &'a [ReportedProcess],
    pub shared_databases: &'a [SharedDatabase],
}

/// 16 hexadecimal characters that change when the folder is replaced or the
/// removal would do something else than the preview said.
pub fn digest_of(input: &DigestInput) -> String {
    let mut hasher = Sha256::new();
    let mut feed = |text: &str| feed_field(&mut hasher, text);
    feed(&input.path.display().to_string());
    feed(input.identity);
    feed(input.git_folder);
    match input.branch {
        Some(branch) => feed(&format!("{}:{}", branch.name, branch.will_be_deleted)),
        None => feed("detached"),
    }
    for process in input.will_stop {
        feed(&format!("stop:{}:{}", process.pid, process.comm));
    }
    for database in input.shared_databases {
        feed(&database_field(database));
    }
    hex_of(hasher)
}

/// The digest of the preview of a gone folder: its path, the instance and
/// everything that would be deleted.
pub fn digest_of_gone(
    path: &Path,
    instance: &str,
    remains: Option<&RemainsReport>,
    will_stop: &[ReportedProcess],
    shared_databases: &[SharedDatabase],
) -> String {
    let mut hasher = Sha256::new();
    let mut feed = |text: &str| feed_field(&mut hasher, text);
    feed(&path.display().to_string());
    feed("folder missing");
    feed(instance);
    feed(&remains.map_or_else(|| "unexamined".to_owned(), to_line));
    for process in will_stop {
        feed(&format!("stop:{}:{}", process.pid, process.comm));
    }
    for database in shared_databases {
        feed(&database_field(database));
    }
    hex_of(hasher)
}

/// The digest of the preview of a leftover: its path, everything it holds and
/// everything its instance would lose.
pub fn digest_of_leftover(
    path: &Path,
    contents: Option<[u8; 32]>,
    instance: Option<&str>,
    remains: Option<&RemainsReport>,
    will_stop: &[ReportedProcess],
    shared_databases: &[SharedDatabase],
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(contents.unwrap_or_default());
    let mut feed = |text: &str| feed_field(&mut hasher, text);
    feed(&path.display().to_string());
    feed("leftover");
    feed(instance.unwrap_or_default());
    feed(&remains.map_or_else(|| "none".to_owned(), to_line));
    for process in will_stop {
        feed(&format!("stop:{}:{}", process.pid, process.comm));
    }
    for database in shared_databases {
        feed(&database_field(database));
    }
    hex_of(hasher)
}

fn feed_field(hasher: &mut Sha256, text: &str) {
    hasher.update(text.as_bytes());
    hasher.update([DIGEST_FIELD_SEPARATOR]);
}

fn database_field(database: &SharedDatabase) -> String {
    format!("database:{}:{}", database.server, database.database)
}

fn hex_of(hasher: Sha256) -> String {
    let hash = hasher.finalize();
    hash.iter()
        .take(DIGEST_BYTES)
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// `ds worktree rm --yes --json`, when the worktree is removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemovedReport {
    pub version: u8,
    pub outcome: &'static str,
    pub path: String,
    pub branch: &'static str,
    pub warnings: Vec<String>,
}

/// `ds worktree rm --yes --json`, when nothing was removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RefusedReport {
    pub version: u8,
    pub outcome: &'static str,
    pub code: &'static str,
    pub message: String,
    pub blockers: Vec<Blocker>,
}

/// `ds worktree rm --yes --json`, when the tool itself failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FailedReport {
    pub version: u8,
    pub outcome: &'static str,
    pub message: String,
}

/// The report of a removal that did not happen, and the exit code that goes
/// with it: a refusal (1) names a code, a failure of the tool (2) does not.
pub fn report_of_failure(failure: &RemovalFailure) -> (String, u8) {
    let code = failure.exit_code();
    if code != exit_code::ERROR {
        return (failed_json(failure.to_string()), code);
    }
    let blockers = blockers_of_failure(failure);
    let word = blockers.first().map_or_else(
        || failure.kept_code().word(),
        |blocker| blocker.code().word(),
    );
    let report = RefusedReport {
        version: REPORT_VERSION,
        outcome: "refused",
        code: word,
        message: failure.to_string(),
        blockers,
    };
    (to_line(&report), code)
}

/// The refusal for blockers found by the preview of this very command.
pub fn refusal_of_blockers(path: &Path, blockers: Vec<Blocker>) -> String {
    let reasons: Vec<String> = blockers.iter().map(Blocker::describe).collect();
    let word = blockers
        .first()
        .map_or(KeptCode::Other.word(), |blocker| blocker.code().word());
    to_line(&RefusedReport {
        version: REPORT_VERSION,
        outcome: "refused",
        code: word,
        message: format!(
            "{} cannot be removed: {}",
            path.display(),
            reasons.join(", ")
        ),
        blockers,
    })
}

/// The refusal when the worktree is not the one `--expect` named.
pub fn refusal_changed(path: &Path) -> String {
    let failure = RemovalFailure::ChangedSincePreview(path.to_path_buf());
    report_of_failure(&failure).0
}

/// The report of a failure of the tool, outside a removal.
pub fn failed_json(message: String) -> String {
    to_line(&FailedReport {
        version: REPORT_VERSION,
        outcome: "failed",
        message,
    })
}

/// The report of a removed worktree.
pub fn removed_json(path: &Path, is_branch_deleted: bool, warnings: Vec<String>) -> String {
    to_line(&RemovedReport {
        version: REPORT_VERSION,
        outcome: "removed",
        path: path.display().to_string(),
        branch: if is_branch_deleted { "deleted" } else { "kept" },
        warnings,
    })
}

/// A report on one line, ended by a newline.
pub fn to_line<T: Serialize>(report: &T) -> String {
    let mut line = serde_json::to_string(report).unwrap_or_else(|_| failed_fallback());
    line.push('\n');
    line
}

fn failed_fallback() -> String {
    format!(
        r#"{{"version":{REPORT_VERSION},"outcome":"failed","message":"the report could not be written"}}"#
    )
}

fn blockers_of_failure(failure: &RemovalFailure) -> Vec<Blocker> {
    match failure {
        RemovalFailure::NotLinkedWorktree(_) => vec![Blocker::MainCheckout],
        RemovalFailure::Locked(_) => vec![Blocker::Locked],
        RemovalFailure::InUse { processes, .. } => processes
            .iter()
            .map(|process| Blocker::Process {
                pid: process.pid,
                comm: process.comm.clone(),
            })
            .collect(),
        RemovalFailure::SessionsActive { sessions, .. } => sessions
            .iter()
            .map(|lease| session_blocker(lease, &[]))
            .collect(),
        RemovalFailure::UnsavedWork { work, .. }
        | RemovalFailure::UnsavedWorkInSession { work, .. } => [
            (work.uncommitted_changes, true),
            (work.unreachable_commits, false),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, is_uncommitted)| {
            if is_uncommitted {
                Blocker::UncommittedChanges { count }
            } else {
                Blocker::UnreachableCommits { count }
            }
        })
        .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;
    use crate::commands::worktree_removal::UnsavedWork;

    fn clean_findings() -> Findings<'static> {
        Findings {
            uncommitted_changes: Some(0),
            unreachable_commits: Some(0),
            sessions: &[],
            records: &[],
            in_use: &[],
            is_locked: false,
            is_main_checkout: false,
            is_unexamined: false,
        }
    }

    fn input_with<'a>(
        path: &'a Path,
        identity: &'a str,
        will_stop: &'a [ReportedProcess],
    ) -> DigestInput<'a> {
        DigestInput {
            path,
            identity,
            git_folder: "gitdir: /repo/.git/worktrees/feat",
            branch: None,
            will_stop,
            shared_databases: &[],
        }
    }

    #[test]
    fn should_have_no_blocker_when_the_worktree_holds_nothing() {
        assert_eq!(blockers_of(&clean_findings()), Vec::<Blocker>::new());
    }

    #[test]
    fn should_list_every_blocker_in_the_order_of_the_contract() {
        let lease = SessionLease {
            session: SessionProcess {
                pid: 9,
                start_time: 1,
            },
            session_id: Some("0b6c1a52".to_owned()),
        };
        let record = SessionRecord {
            session: lease.session,
            id: None,
            title: Some("Refonte".to_owned()),
            cwd: PathBuf::from("/wt"),
        };
        let leases = [lease];
        let records = [record];
        let processes = [ProcessSummary {
            pid: 4242,
            comm: "nvim".to_owned(),
        }];
        let findings = Findings {
            uncommitted_changes: Some(3),
            unreachable_commits: Some(1),
            sessions: &leases,
            records: &records,
            in_use: &processes,
            is_locked: true,
            is_main_checkout: true,
            ..clean_findings()
        };

        let value = serde_json::to_value(blockers_of(&findings)).unwrap();

        assert_eq!(
            value,
            json!([
                {"code": "uncommitted_changes", "count": 3},
                {"code": "unreachable_commits", "count": 1},
                {"code": "session", "id": "0b6c1a52", "title": "Refonte"},
                {"code": "process", "pid": 4242, "comm": "nvim"},
                {"code": "locked"},
                {"code": "main_checkout"},
            ])
        );
    }

    #[test]
    fn should_block_as_unexamined_when_a_count_could_not_be_computed() {
        let findings = Findings {
            unreachable_commits: None,
            ..clean_findings()
        };

        assert_eq!(blockers_of(&findings), vec![Blocker::Unexamined]);
    }

    #[test]
    fn should_give_a_digest_of_sixteen_hexadecimal_characters() {
        let digest = digest_of(&input_with(Path::new("/wt/feat"), "1:2:3", &[]));

        assert_eq!(digest.len(), 16);
        assert!(digest.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }

    #[test]
    fn should_change_the_digest_when_the_folder_is_replaced_under_the_same_path() {
        let first = digest_of(&input_with(Path::new("/wt/feat"), "1:2:3", &[]));
        let second = digest_of(&input_with(Path::new("/wt/feat"), "9:2:3", &[]));

        assert_ne!(first, second);
    }

    #[test]
    fn should_change_the_digest_when_the_processes_to_stop_change() {
        let stopped = [ReportedProcess {
            pid: 4100,
            comm: "node".to_owned(),
        }];

        let first = digest_of(&input_with(Path::new("/wt/feat"), "1:2:3", &[]));
        let second = digest_of(&input_with(Path::new("/wt/feat"), "1:2:3", &stopped));

        assert_ne!(first, second);
    }

    #[test]
    fn should_keep_the_digest_when_nothing_changed() {
        let first = digest_of(&input_with(Path::new("/wt/feat"), "1:2:3", &[]));
        let second = digest_of(&input_with(Path::new("/wt/feat"), "1:2:3", &[]));

        assert_eq!(first, second);
    }

    #[test]
    fn should_name_the_first_blocker_in_a_refusal_for_unsaved_work() {
        let failure = RemovalFailure::UnsavedWork {
            path: PathBuf::from("/wt/feat"),
            work: UnsavedWork {
                uncommitted_changes: 2,
                unreachable_commits: 1,
            },
        };

        let (line, code) = report_of_failure(&failure);
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();

        assert_eq!(code, exit_code::ERROR);
        assert_eq!(value["outcome"], "refused");
        assert_eq!(value["code"], "uncommitted_changes");
        assert_eq!(
            value["blockers"][1],
            json!({"code": "unreachable_commits", "count": 1})
        );
    }

    #[test]
    fn should_refuse_with_the_code_changed_when_the_worktree_is_not_the_one_shown() {
        let value: serde_json::Value =
            serde_json::from_str(&refusal_changed(Path::new("/wt/feat"))).unwrap();

        assert_eq!(value["outcome"], "refused");
        assert_eq!(value["code"], "changed");
        assert_eq!(value["blockers"], json!([]));
    }

    #[test]
    fn should_report_a_failure_of_the_tool_as_failed_with_exit_code_2() {
        let failure = RemovalFailure::Checkout(crate::checkout::CheckoutError::Budget(
            crate::deadline::BudgetExhausted,
        ));

        let (line, code) = report_of_failure(&failure);
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();

        assert_eq!(code, exit_code::TOOL_FAILURE);
        assert_eq!(value["outcome"], "failed");
    }
}
