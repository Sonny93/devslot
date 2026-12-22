//! Session records: the `SessionStart` hook writes what Claude Code says about
//! a session (its id, its title when the user named it, the folder it started
//! in) to `<state dir>/sessions/<claude pid>-<start time>`, so `ds ls` can
//! name the sessions it sees. A record lives until its session dies: the next
//! write sweeps the dead ones. The files are untrusted when read: bounded in
//! size and number, never followed through a link, every string checked.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::instance_processes::SessionProcess;
use crate::session_leases::safe_session_id;

const SESSIONS_DIRECTORY: &str = "sessions";
const NAME_SEPARATOR: char = '-';
const TEMPORARY_SUFFIX: &str = ".tmp-";
const RECORD_FILE_MODE: u32 = 0o600;
const DIRECTORY_MODE: u32 = 0o700;
const MAX_RECORD_BYTES: u64 = 4096;
const MAX_RECORDS: usize = 500;
/// The most characters of a session title that are kept.
pub const MAX_TITLE_CHARACTERS: usize = 120;

/// What the hook knows about a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRecord {
    /// The `claude` process of the session.
    pub session: SessionProcess,
    /// The session id, when it is safe to print.
    pub id: Option<String>,
    /// The title the user gave the session, cleaned.
    pub title: Option<String>,
    /// The folder the session started in.
    pub cwd: PathBuf,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredRecord {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    session_title: Option<String>,
    cwd: PathBuf,
}

/// The text with the characters that could rewrite the line shown escaped.
pub fn visible(text: &str) -> String {
    text.chars()
        .map(|character| {
            if is_hidden_character(character) {
                character.escape_unicode().to_string()
            } else {
                character.to_string()
            }
        })
        .collect()
}

/// Whether `character` could hide or reorder text on a screen: a control
/// character, a zero-width one or a bidirectional override or isolate.
pub fn is_hidden_character(character: char) -> bool {
    character.is_control()
        || matches!(
            character,
            '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{2069}' | '\u{FEFF}'
        )
}

/// `text` without control characters or surrounding blanks, cut to
/// [`MAX_TITLE_CHARACTERS`]; `None` when nothing is left.
pub fn clean_title(text: &str) -> Option<String> {
    let cleaned: String = text
        .chars()
        .filter(|character| !is_hidden_character(*character))
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(MAX_TITLE_CHARACTERS).collect())
}

/// Records `record` and deletes the records of sessions `is_alive` says are
/// gone. The id and the title are cleaned first.
pub fn write(
    state_directory: &Path,
    record: &SessionRecord,
    is_alive: &dyn Fn(SessionProcess) -> bool,
) -> io::Result<()> {
    let folder = sessions_directory(state_directory);
    DirBuilder::new()
        .recursive(true)
        .mode(DIRECTORY_MODE)
        .create(&folder)?;
    sweep_dead(&folder, is_alive);
    let stored = StoredRecord {
        id: record
            .id
            .as_deref()
            .and_then(safe_session_id)
            .map(str::to_owned),
        session_title: record.title.as_deref().and_then(clean_title),
        cwd: record.cwd.clone(),
    };
    let content = serde_json::to_vec(&stored).map_err(io::Error::other)?;
    write_atomically(&folder, record.session, &content)
}

/// The records of the sessions `is_alive` says run. Nothing is deleted.
pub fn live(
    state_directory: &Path,
    is_alive: &dyn Fn(SessionProcess) -> bool,
) -> Vec<SessionRecord> {
    let Ok(entries) = fs::read_dir(sessions_directory(state_directory)) else {
        return Vec::new();
    };
    let mut records: Vec<SessionRecord> = entries
        .flatten()
        .take(MAX_RECORDS)
        .filter_map(|entry| {
            let session = entry.file_name().to_str().and_then(parse_name)?;
            if !is_alive(session) {
                return None;
            }
            read_record(&entry.path(), session)
        })
        .collect();
    records.sort_by_key(|record| (record.session.pid, record.session.start_time));
    records
}

fn sessions_directory(state_directory: &Path) -> PathBuf {
    state_directory.join(SESSIONS_DIRECTORY)
}

fn record_name(session: SessionProcess) -> String {
    format!("{}{NAME_SEPARATOR}{}", session.pid, session.start_time)
}

fn parse_name(name: &str) -> Option<SessionProcess> {
    let (pid, start_time) = name.split_once(NAME_SEPARATOR)?;
    let session = SessionProcess {
        pid: pid.parse().ok().filter(|pid| *pid > 0)?,
        start_time: start_time.parse().ok()?,
    };
    (record_name(session) == name).then_some(session)
}

fn sweep_dead(folder: &Path, is_alive: &dyn Fn(SessionProcess) -> bool) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten().take(MAX_RECORDS) {
        let Some(session) = entry.file_name().to_str().and_then(parse_name) else {
            continue;
        };
        if !is_alive(session) && entry.file_type().is_ok_and(|kind| kind.is_file()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn write_atomically(folder: &Path, session: SessionProcess, content: &[u8]) -> io::Result<()> {
    let temporary = folder.join(format!(
        ".{}{TEMPORARY_SUFFIX}{}",
        record_name(session),
        std::process::id()
    ));
    let _ = fs::remove_file(&temporary);
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(RECORD_FILE_MODE)
        .custom_flags(no_follow_flag())
        .open(&temporary)
        .and_then(|mut file| file.write_all(content))
        .and_then(|()| fs::rename(&temporary, folder.join(record_name(session))));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

fn read_record(path: &Path, session: SessionProcess) -> Option<SessionRecord> {
    let file = open_regular_file(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_RECORD_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if u64::try_from(bytes.len()).is_ok_and(|length| length > MAX_RECORD_BYTES) {
        return None;
    }
    let stored: StoredRecord = serde_json::from_slice(&bytes).ok()?;
    Some(SessionRecord {
        session,
        id: stored
            .id
            .as_deref()
            .and_then(safe_session_id)
            .map(str::to_owned),
        title: stored.session_title.as_deref().and_then(clean_title),
        cwd: stored.cwd,
    })
}

fn open_regular_file(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(no_follow_flag() | non_blocking_flag())
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    Ok(file)
}

fn no_follow_flag() -> i32 {
    i32::try_from(rustix::fs::OFlags::NOFOLLOW.bits()).unwrap_or_default()
}

fn non_blocking_flag() -> i32 {
    i32::try_from(rustix::fs::OFlags::NONBLOCK.bits()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;
    use std::process::Command;

    use pretty_assertions::assert_eq;

    use super::*;

    const ALWAYS_ALIVE: &dyn Fn(SessionProcess) -> bool = &|_| true;

    fn session(pid: i32) -> SessionProcess {
        SessionProcess {
            pid,
            start_time: 700,
        }
    }

    fn record(pid: i32, id: Option<&str>, title: Option<&str>) -> SessionRecord {
        SessionRecord {
            session: session(pid),
            id: id.map(str::to_owned),
            title: title.map(str::to_owned),
            cwd: PathBuf::from("/work/feat"),
        }
    }

    #[test]
    fn should_read_back_what_was_recorded() {
        let state = tempfile::tempdir().unwrap();
        let written = record(10, Some("0b6c1a52-7f4e"), Some("Refonte des tunnels"));

        write(state.path(), &written, ALWAYS_ALIVE).unwrap();

        assert_eq!(live(state.path(), ALWAYS_ALIVE), vec![written]);
    }

    #[test]
    fn should_record_the_file_readable_by_its_owner_only() {
        let state = tempfile::tempdir().unwrap();

        write(state.path(), &record(10, None, None), ALWAYS_ALIVE).unwrap();

        let mode = fs::metadata(state.path().join("sessions/10-700"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn should_clean_the_title_and_drop_an_unsafe_id_when_recording() {
        let state = tempfile::tempdir().unwrap();
        let written = record(10, Some("a b;rm"), Some("  tunnels\u{1b}[31m\nrouges  "));

        write(state.path(), &written, ALWAYS_ALIVE).unwrap();

        let read = live(state.path(), ALWAYS_ALIVE);
        assert_eq!(read[0].id, None);
        assert_eq!(read[0].title.as_deref(), Some("tunnels[31mrouges"));
    }

    #[test]
    fn should_drop_the_characters_that_reorder_or_hide_text_from_a_title() {
        assert_eq!(clean_title("a\u{202E}b\u{200B}c"), Some("abc".to_owned()));
    }

    #[test]
    fn should_cut_a_long_title() {
        assert_eq!(
            clean_title(&"t".repeat(500)).map(|title| title.chars().count()),
            Some(MAX_TITLE_CHARACTERS)
        );
    }

    #[test]
    fn should_keep_no_title_when_only_blanks_are_left() {
        assert_eq!(clean_title(" \t\u{7} "), None);
    }

    #[test]
    fn should_sweep_the_records_of_dead_sessions_when_writing() {
        let state = tempfile::tempdir().unwrap();
        write(state.path(), &record(10, None, None), ALWAYS_ALIVE).unwrap();

        write(state.path(), &record(11, None, None), &|session| {
            session.pid == 11
        })
        .unwrap();

        let pids: Vec<i32> = live(state.path(), ALWAYS_ALIVE)
            .iter()
            .map(|found| found.session.pid)
            .collect();
        assert_eq!(pids, vec![11]);
    }

    #[test]
    fn should_not_list_the_record_of_a_dead_session_nor_delete_it() {
        let state = tempfile::tempdir().unwrap();
        write(state.path(), &record(10, None, None), ALWAYS_ALIVE).unwrap();

        let found = live(state.path(), &|_| false);

        assert_eq!(found, Vec::new());
        assert!(state.path().join("sessions/10-700").exists());
    }

    #[test]
    fn should_ignore_a_file_that_is_not_named_after_a_session() {
        let state = tempfile::tempdir().unwrap();
        write(state.path(), &record(10, None, None), ALWAYS_ALIVE).unwrap();
        fs::write(state.path().join("sessions/notes"), "{}").unwrap();
        fs::write(state.path().join("sessions/010-700"), "{}").unwrap();

        assert_eq!(live(state.path(), ALWAYS_ALIVE).len(), 1);
    }

    #[test]
    fn should_ignore_a_record_that_is_not_valid_or_too_large() {
        let state = tempfile::tempdir().unwrap();
        let folder = state.path().join("sessions");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("10-700"), "not json").unwrap();
        fs::write(folder.join("11-700"), "x".repeat(5000)).unwrap();

        assert_eq!(live(state.path(), ALWAYS_ALIVE), Vec::new());
    }

    #[test]
    fn should_sanitize_what_a_tampered_record_holds_when_reading() {
        let state = tempfile::tempdir().unwrap();
        let folder = state.path().join("sessions");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("10-700"),
            r#"{"id":"../../etc","session_title":"a\u001b[0mb","cwd":"/work"}"#,
        )
        .unwrap();

        let read = live(state.path(), ALWAYS_ALIVE);

        assert_eq!(read[0].id, None);
        assert_eq!(read[0].title.as_deref(), Some("a[0mb"));
    }

    #[test]
    fn should_not_block_on_a_fifo_named_like_a_record() {
        let state = tempfile::tempdir().unwrap();
        let folder = state.path().join("sessions");
        fs::create_dir_all(&folder).unwrap();
        Command::new("mkfifo")
            .arg(folder.join("10-700"))
            .status()
            .unwrap();

        assert_eq!(live(state.path(), ALWAYS_ALIVE), Vec::new());
    }
}
