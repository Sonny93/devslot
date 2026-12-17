//! The worktrees Claude Code asked to remove and that are still there: the
//! `WorktreeRemove` hook cannot tell the user anything once the session is
//! gone, so it leaves a small entry that `ds ls` and `ds worktree rm` show.
//! Entries live in `<state dir>/worktrees/kept/`, one file per worktree. They
//! hold a path, a short reason and a date, never an environment value.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::worktree_identity::WorktreeIdentity;
use crate::worktree_lock::{WorktreeKey, worktrees_directory};

const KEPT_DIRECTORY: &str = "kept";
const PATH_PREFIX: &str = "path=";
const REASON_PREFIX: &str = "reason=";
const DATE_PREFIX: &str = "date=";
const IDENTITY_PREFIX: &str = "identity=";
const CODE_PREFIX: &str = "code=";
const TEMP_EXTENSION_PREFIX: &str = "tmp-";
const SECONDS_PER_DAY: u64 = 86_400;

/// Why a worktree was kept, as a closed vocabulary a client can switch on.
/// `ds ls --json` prints the word of each code; a client reads a word it does
/// not know as `other`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptCode {
    /// The folder is the main checkout, not a linked worktree.
    MainCheckout,
    /// Git locked the worktree.
    Locked,
    /// A program runs inside it.
    Process,
    /// A Claude Code session uses it.
    Session,
    /// It holds uncommitted changes.
    UncommittedChanges,
    /// It holds commits no branch reaches.
    UnreachableCommits,
    /// It holds unsaved work, without telling the two kinds above apart.
    UnsavedWork,
    /// It could not be examined.
    Unexamined,
    /// It changed while it was being removed.
    Changed,
    /// Another creation or removal of it was running.
    Busy,
    /// Git could not remove it.
    GitFailed,
    /// Its app could not be stopped.
    AppNotStopped,
    /// An entry written before the codes existed, or by a newer version.
    Other,
}

const ALL_CODES: [KeptCode; 13] = [
    KeptCode::MainCheckout,
    KeptCode::Locked,
    KeptCode::Process,
    KeptCode::Session,
    KeptCode::UncommittedChanges,
    KeptCode::UnreachableCommits,
    KeptCode::UnsavedWork,
    KeptCode::Unexamined,
    KeptCode::Changed,
    KeptCode::Busy,
    KeptCode::GitFailed,
    KeptCode::AppNotStopped,
    KeptCode::Other,
];

impl KeptCode {
    /// The word `ds ls --json` prints and the entry stores.
    pub const fn word(self) -> &'static str {
        match self {
            Self::MainCheckout => "main_checkout",
            Self::Locked => "locked",
            Self::Process => "process",
            Self::Session => "session",
            Self::UncommittedChanges => "uncommitted_changes",
            Self::UnreachableCommits => "unreachable_commits",
            Self::UnsavedWork => "unsaved_work",
            Self::Unexamined => "unexamined",
            Self::Changed => "changed",
            Self::Busy => "busy",
            Self::GitFailed => "git_failed",
            Self::AppNotStopped => "app_not_stopped",
            Self::Other => "other",
        }
    }

    /// The code of `word`; `Other` for a word this version does not know.
    pub fn from_word(word: &str) -> Self {
        ALL_CODES
            .into_iter()
            .find(|code| code.word() == word)
            .unwrap_or(Self::Other)
    }
}

/// A worktree that was asked to be removed and is still there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptWorktree {
    /// The worktree.
    pub path: PathBuf,
    /// Why it was kept, as a code.
    pub code: KeptCode,
    /// Why it was kept, in a few words.
    pub reason: String,
    /// The UTC date of the request, `YYYY-MM-DD`.
    pub date: String,
}

/// An entry as stored: what is shown, and which folder it was written for.
struct StoredEntry {
    kept: KeptWorktree,
    identity: WorktreeIdentity,
}

impl StoredEntry {
    fn to_text(&self) -> String {
        format!(
            "{PATH_PREFIX}{}\n{CODE_PREFIX}{}\n{REASON_PREFIX}{}\n{DATE_PREFIX}{}\n{IDENTITY_PREFIX}{}\n",
            self.kept.path.display(),
            self.kept.code.word(),
            single_line(&self.kept.reason),
            self.kept.date,
            self.identity.to_text()
        )
    }

    fn from_text(text: &str) -> Option<Self> {
        let value_of = |prefix: &str| text.lines().find_map(|line| line.strip_prefix(prefix));
        Some(Self {
            kept: KeptWorktree {
                path: PathBuf::from(value_of(PATH_PREFIX)?),
                code: value_of(CODE_PREFIX).map_or(KeptCode::Other, KeptCode::from_word),
                reason: value_of(REASON_PREFIX)?.to_owned(),
                date: value_of(DATE_PREFIX)?.to_owned(),
            },
            identity: WorktreeIdentity::from_text(value_of(IDENTITY_PREFIX)?)?,
        })
    }

    /// Whether the folder at the path is still the one the entry was written for.
    fn is_current(&self) -> bool {
        WorktreeIdentity::of(&self.kept.path)
            .is_ok_and(|current| current.is_same_folder_as(&self.identity))
    }
}

fn single_line(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect()
}

fn kept_directory(state_directory: &Path) -> PathBuf {
    worktrees_directory(state_directory).join(KEPT_DIRECTORY)
}

fn entry_path(state_directory: &Path, key: &WorktreeKey) -> PathBuf {
    kept_directory(state_directory).join(key.file_stem())
}

/// Records that the worktree of `key` was asked to be removed at `now` and
/// kept for `reason`, which `code` names, tied to the folder that is there now: nothing is written
/// when there is none. Written atomically: a temporary file, then a rename.
pub fn record(
    state_directory: &Path,
    key: &WorktreeKey,
    (code, reason): (KeptCode, &str),
    now: SystemTime,
) -> std::io::Result<()> {
    let entry = StoredEntry {
        kept: KeptWorktree {
            path: key.path().to_path_buf(),
            code,
            reason: reason.to_owned(),
            date: utc_date(now),
        },
        identity: WorktreeIdentity::of(key.path())?,
    };
    if entry.kept.path.to_string_lossy().contains('\n') {
        return Err(std::io::Error::other("the path holds a line break"));
    }
    let path = entry_path(state_directory, key);
    std::fs::create_dir_all(kept_directory(state_directory))?;
    let temp = path.with_extension(format!("{TEMP_EXTENSION_PREFIX}{}", std::process::id()));
    let mut file = std::fs::File::create(&temp)?;
    file.write_all(entry.to_text().as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&temp, path)
}

/// Deletes the entry of `key`; a missing one is fine.
pub fn forget(state_directory: &Path, key: &WorktreeKey) {
    let _ = std::fs::remove_file(entry_path(state_directory, key));
}

/// The entry of `key`. An entry whose worktree is gone or was replaced by
/// another folder is deleted and `None`.
pub fn read(state_directory: &Path, key: &WorktreeKey) -> Option<KeptWorktree> {
    read_entry(&entry_path(state_directory, key))
}

/// Every entry whose worktree is still the one it was written for, by path.
/// The others are deleted.
pub fn list(state_directory: &Path) -> Vec<KeptWorktree> {
    let Ok(entries) = std::fs::read_dir(kept_directory(state_directory)) else {
        return Vec::new();
    };
    let mut kept: Vec<KeptWorktree> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_none())
        .filter_map(|path| read_entry(&path))
        .collect();
    kept.sort_by(|first, second| first.path.cmp(&second.path));
    kept
}

fn read_entry(path: &Path) -> Option<KeptWorktree> {
    let text = std::fs::read_to_string(path).ok()?;
    let Some(entry) = StoredEntry::from_text(&text).filter(StoredEntry::is_current) else {
        let _ = std::fs::remove_file(path);
        return None;
    };
    Some(entry.kept)
}

/// The UTC date of `moment` as `YYYY-MM-DD`.
pub fn utc_date(moment: SystemTime) -> String {
    let seconds = moment
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let (year, month, day) = civil_from_days(seconds / SECONDS_PER_DAY);
    format!("{year:04}-{month:02}-{day:02}")
}

/// `seconds` since the Unix epoch as an RFC 3339 UTC date, `YYYY-MM-DDTHH:MM:SSZ`.
pub fn utc_timestamp(seconds: u64) -> String {
    let (year, month, day) = civil_from_days(seconds / SECONDS_PER_DAY);
    let second_of_day = seconds % SECONDS_PER_DAY;
    let (hour, minute, second) = (
        second_of_day / 3_600,
        second_of_day % 3_600 / 60,
        second_of_day % 60,
    );
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// The proleptic Gregorian date of a number of days since 1970-01-01.
fn civil_from_days(days_since_epoch: u64) -> (u64, u64, u64) {
    const DAYS_PER_ERA: u64 = 146_097;
    const DAYS_FROM_0000_TO_1970: u64 = 719_468;
    let days = days_since_epoch + DAYS_FROM_0000_TO_1970;
    let era = days / DAYS_PER_ERA;
    let day_of_era = days % DAYS_PER_ERA;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_write_a_unix_time_as_an_rfc_3339_utc_date() {
        assert_eq!(utc_timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_timestamp(1_765_856_000), "2025-12-16T03:33:20Z");
        assert_eq!(utc_timestamp(1_709_251_199), "2024-02-29T23:59:59Z");
    }

    const LOCKED: (KeptCode, &str) = (KeptCode::Locked, "locked");

    fn moment(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    fn existing_worktree(parent: &Path, name: &str) -> WorktreeKey {
        std::fs::create_dir_all(parent.join(name)).unwrap();
        std::fs::write(parent.join(name).join(".git"), "gitdir: x").unwrap();
        WorktreeKey::of(&parent.join(name)).unwrap()
    }

    #[test]
    fn should_format_the_utc_date_of_a_moment() {
        assert_eq!(utc_date(moment(0)), "1970-01-01");
        assert_eq!(utc_date(moment(1_700_000_000)), "2023-11-14");
        assert_eq!(utc_date(moment(1_709_164_800)), "2024-02-29");
    }

    #[test]
    fn should_read_back_what_was_recorded() {
        let state = tempfile::tempdir().unwrap();
        let worktrees = tempfile::tempdir().unwrap();
        let key = existing_worktree(worktrees.path(), "feat");

        record(
            state.path(),
            &key,
            (KeptCode::Process, "in use by 12 (node)"),
            moment(1_700_000_000),
        )
        .unwrap();

        assert_eq!(
            read(state.path(), &key),
            Some(KeptWorktree {
                path: key.path().to_path_buf(),
                code: KeptCode::Process,
                reason: "in use by 12 (node)".to_owned(),
                date: "2023-11-14".to_owned(),
            })
        );
    }

    #[test]
    fn should_ignore_and_delete_an_entry_whose_worktree_is_gone() {
        let state = tempfile::tempdir().unwrap();
        let worktrees = tempfile::tempdir().unwrap();
        let key = existing_worktree(worktrees.path(), "feat");
        record(state.path(), &key, LOCKED, moment(0)).unwrap();
        std::fs::remove_dir_all(key.path()).unwrap();

        assert_eq!(list(state.path()), Vec::new());

        assert!(!entry_path(state.path(), &key).exists());
    }

    #[test]
    fn should_ignore_and_delete_an_entry_whose_folder_was_replaced_by_another() {
        let state = tempfile::tempdir().unwrap();
        let worktrees = tempfile::tempdir().unwrap();
        let key = existing_worktree(worktrees.path(), "feat");
        record(state.path(), &key, LOCKED, moment(0)).unwrap();
        std::fs::rename(key.path(), worktrees.path().join("feat-old")).unwrap();
        existing_worktree(worktrees.path(), "feat");

        assert_eq!(read(state.path(), &key), None);

        assert!(!entry_path(state.path(), &key).exists());
    }

    #[test]
    fn should_write_nothing_when_the_worktree_does_not_exist() {
        let state = tempfile::tempdir().unwrap();
        let worktrees = tempfile::tempdir().unwrap();
        let key = existing_worktree(worktrees.path(), "feat");
        std::fs::remove_dir_all(key.path()).unwrap();

        let result = record(state.path(), &key, LOCKED, moment(0));

        assert!(result.is_err());
        assert!(!entry_path(state.path(), &key).exists());
    }

    #[test]
    fn should_forget_only_the_entry_of_the_key() {
        let state = tempfile::tempdir().unwrap();
        let worktrees = tempfile::tempdir().unwrap();
        let key = existing_worktree(worktrees.path(), "feat");
        let neighbour = existing_worktree(worktrees.path(), "other");
        record(state.path(), &key, LOCKED, moment(0)).unwrap();
        record(state.path(), &neighbour, LOCKED, moment(0)).unwrap();

        forget(state.path(), &key);

        assert_eq!(read(state.path(), &key), None);
        assert!(read(state.path(), &neighbour).is_some());
    }

    #[test]
    fn should_list_the_entries_by_path_and_skip_temporary_files() {
        let state = tempfile::tempdir().unwrap();
        let worktrees = tempfile::tempdir().unwrap();
        let second = existing_worktree(worktrees.path(), "b");
        let first = existing_worktree(worktrees.path(), "a");
        record(state.path(), &second, LOCKED, moment(0)).unwrap();
        record(state.path(), &first, LOCKED, moment(0)).unwrap();
        std::fs::write(kept_directory(state.path()).join("abcd.tmp-1"), "path=/x").unwrap();

        let paths: Vec<PathBuf> = list(state.path())
            .into_iter()
            .map(|kept| kept.path)
            .collect();

        assert_eq!(
            paths,
            vec![first.path().to_path_buf(), second.path().to_path_buf()]
        );
    }

    #[test]
    fn should_keep_the_reason_on_one_line() {
        let state = tempfile::tempdir().unwrap();
        let worktrees = tempfile::tempdir().unwrap();
        let key = existing_worktree(worktrees.path(), "feat");

        record(
            state.path(),
            &key,
            (KeptCode::Other, "first\nsecond"),
            moment(0),
        )
        .unwrap();

        assert_eq!(read(state.path(), &key).unwrap().reason, "first second");
    }

    #[test]
    fn should_read_an_entry_written_before_the_codes_as_other() {
        let state = tempfile::tempdir().unwrap();
        let worktrees = tempfile::tempdir().unwrap();
        let key = existing_worktree(worktrees.path(), "feat");
        record(state.path(), &key, LOCKED, moment(0)).unwrap();
        let file = entry_path(state.path(), &key);
        let text = std::fs::read_to_string(&file).unwrap();
        let without_code = text
            .lines()
            .filter(|line| !line.starts_with(CODE_PREFIX))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        std::fs::write(&file, without_code).unwrap();

        assert_eq!(read(state.path(), &key).unwrap().code, KeptCode::Other);
    }

    #[test]
    fn should_read_a_code_this_version_does_not_know_as_other() {
        assert_eq!(KeptCode::from_word("something_new"), KeptCode::Other);
        assert_eq!(
            KeptCode::from_word("app_not_stopped"),
            KeptCode::AppNotStopped
        );
    }
}
