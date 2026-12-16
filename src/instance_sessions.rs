//! The Claude Code sessions `ds ls` sees in a checkout. Three sources, none
//! of them complete: the leases of the worktree, the records the
//! `SessionStart` hook wrote, and the `claude` processes running in the
//! checkout. A session started without hooks (`--tmux`, `-p`) shows up only
//! through its process, with no id and no title.

use std::collections::BTreeMap;
use std::path::Path;

use crate::instance_processes::{ClaudeProcess, SessionProcess};
use crate::report::ListedSession;
use crate::session_leases::SessionLease;
use crate::session_records::SessionRecord;

/// The most sessions listed for one instance.
pub const MAX_SESSIONS: usize = 20;

/// The live sessions attached to the checkout at `path`, by pid, at most
/// [`MAX_SESSIONS`]. A session is attached by its lease, by the folder its
/// record says it started in, or by the folder its process runs in; its id and
/// title come from its record, else from its lease.
pub fn sessions_of(
    path: &Path,
    leases: &[SessionLease],
    records: &[SessionRecord],
    claudes: &[ClaudeProcess],
) -> Vec<ListedSession> {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let mut found: BTreeMap<(i32, u64), ListedSession> = BTreeMap::new();
    for lease in leases {
        found.insert(
            key_of(lease.session),
            ListedSession {
                id: lease.session_id.clone(),
                title: None,
            },
        );
    }
    for record in records.iter().filter(|record| record.cwd.starts_with(path)) {
        found.entry(key_of(record.session)).or_default();
    }
    for claude in claudes
        .iter()
        .filter(|claude| claude.cwd.starts_with(&canonical))
    {
        found.entry(key_of(claude.session)).or_default();
    }
    for record in records {
        if let Some(listed) = found.get_mut(&key_of(record.session)) {
            listed.id = record.id.clone().or_else(|| listed.id.take());
            listed.title.clone_from(&record.title);
        }
    }
    found.into_values().take(MAX_SESSIONS).collect()
}

fn key_of(session: SessionProcess) -> (i32, u64) {
    (session.pid, session.start_time)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use pretty_assertions::assert_eq;

    use super::*;

    const CHECKOUT: &str = "/work/feat";

    fn session(pid: i32) -> SessionProcess {
        SessionProcess { pid, start_time: 1 }
    }

    fn lease(pid: i32, id: Option<&str>) -> SessionLease {
        SessionLease {
            session: session(pid),
            session_id: id.map(str::to_owned),
        }
    }

    fn record(pid: i32, id: &str, title: Option<&str>, cwd: &str) -> SessionRecord {
        SessionRecord {
            session: session(pid),
            id: Some(id.to_owned()),
            title: title.map(str::to_owned),
            cwd: PathBuf::from(cwd),
        }
    }

    fn claude(pid: i32, cwd: &str) -> ClaudeProcess {
        ClaudeProcess {
            session: session(pid),
            cwd: PathBuf::from(cwd),
        }
    }

    fn listed(id: Option<&str>, title: Option<&str>) -> ListedSession {
        ListedSession {
            id: id.map(str::to_owned),
            title: title.map(str::to_owned),
        }
    }

    #[test]
    fn should_list_a_session_known_by_its_process_only_without_id_or_title() {
        let found = sessions_of(
            Path::new(CHECKOUT),
            &[],
            &[],
            &[claude(10, "/work/feat/sub")],
        );

        assert_eq!(found, vec![listed(None, None)]);
    }

    #[test]
    fn should_name_a_session_after_its_record_when_it_has_one() {
        let found = sessions_of(
            Path::new(CHECKOUT),
            &[],
            &[record(10, "abc", Some("Refonte"), "/work/feat")],
            &[claude(10, "/work/feat")],
        );

        assert_eq!(found, vec![listed(Some("abc"), Some("Refonte"))]);
    }

    #[test]
    fn should_attach_a_session_by_the_folder_its_record_says_when_its_process_moved() {
        let found = sessions_of(
            Path::new(CHECKOUT),
            &[],
            &[record(10, "abc", None, "/work/feat")],
            &[claude(10, "/elsewhere")],
        );

        assert_eq!(found, vec![listed(Some("abc"), None)]);
    }

    #[test]
    fn should_list_a_leased_session_once_with_the_id_of_its_lease() {
        let found = sessions_of(
            Path::new(CHECKOUT),
            &[lease(10, Some("leased"))],
            &[],
            &[claude(10, "/work/feat")],
        );

        assert_eq!(found, vec![listed(Some("leased"), None)]);
    }

    #[test]
    fn should_not_list_a_session_of_another_checkout_nor_one_whose_name_only_starts_alike() {
        let found = sessions_of(
            Path::new(CHECKOUT),
            &[],
            &[record(11, "x", None, "/work/feat-other")],
            &[claude(10, "/work/feat-other")],
        );

        assert_eq!(found, Vec::new());
    }

    #[test]
    fn should_list_at_most_twenty_sessions_by_pid() {
        let claudes: Vec<ClaudeProcess> = (1..=30).rev().map(|pid| claude(pid, CHECKOUT)).collect();

        let found = sessions_of(Path::new(CHECKOUT), &[], &[], &claudes);

        assert_eq!(found.len(), MAX_SESSIONS);
    }
}
