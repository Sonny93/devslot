//! The sessions the `Stop` hook already asked to describe their worktree: one
//! empty file per session id in `<state dir>/describe-asked/`, created
//! atomically so that two stops of one session cannot both be the first. A
//! marker only matters while its session runs, so the next claim sweeps the
//! old ones.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::session_leases::safe_session_id;

const PROMPTS_DIRECTORY: &str = "describe-asked";
const MARKER_MODE: u32 = 0o600;
const DIRECTORY_MODE: u32 = 0o700;
const MAX_MARKERS_SWEPT: usize = 500;
const MARKER_LIFETIME: Duration = Duration::from_hours(30 * 24);

/// Marks `session_id` as asked and tells whether this call was the first to.
/// `Ok(false)` when it was already asked, or when the id is not safe to name
/// a file after.
pub fn claim_first_ask(state_directory: &Path, session_id: &str) -> io::Result<bool> {
    let Some(name) = safe_session_id(session_id) else {
        return Ok(false);
    };
    let folder = state_directory.join(PROMPTS_DIRECTORY);
    DirBuilder::new()
        .recursive(true)
        .mode(DIRECTORY_MODE)
        .create(&folder)?;
    sweep_old(&folder, SystemTime::now());
    let created = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(MARKER_MODE)
        .custom_flags(no_follow_flag())
        .open(folder.join(name));
    match created {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error),
    }
}

fn sweep_old(folder: &Path, now: SystemTime) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten().take(MAX_MARKERS_SWEPT) {
        if is_expired(&entry.path(), now) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn is_expired(path: &Path, now: SystemTime) -> bool {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    metadata
        .modified()
        .ok()
        .and_then(|modified| now.duration_since(modified).ok())
        .is_some_and(|age| age > MARKER_LIFETIME)
}

fn no_follow_flag() -> i32 {
    i32::try_from(rustix::fs::OFlags::NOFOLLOW.bits()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_claim_a_session_once() {
        let state = tempfile::tempdir().unwrap();

        let first = claim_first_ask(state.path(), "abc-123").unwrap();
        let second = claim_first_ask(state.path(), "abc-123").unwrap();

        assert!(first);
        assert!(!second);
    }

    #[test]
    fn should_claim_each_session_on_its_own() {
        let state = tempfile::tempdir().unwrap();

        claim_first_ask(state.path(), "first").unwrap();

        assert!(claim_first_ask(state.path(), "second").unwrap());
    }

    #[test]
    fn should_not_claim_an_id_that_is_not_safe_as_a_file_name() {
        let state = tempfile::tempdir().unwrap();

        for id in ["", "../escape", "a/b", "with space"] {
            assert!(!claim_first_ask(state.path(), id).unwrap(), "{id:?}");
        }
        assert!(!state.path().join(PROMPTS_DIRECTORY).exists());
    }

    #[test]
    fn should_sweep_a_marker_older_than_its_lifetime() {
        let state = tempfile::tempdir().unwrap();
        claim_first_ask(state.path(), "old").unwrap();
        let folder = state.path().join(PROMPTS_DIRECTORY);

        sweep_old(
            &folder,
            SystemTime::now() + MARKER_LIFETIME + Duration::from_secs(60),
        );

        assert!(!folder.join("old").exists());
    }

    #[test]
    fn should_keep_a_recent_marker_when_sweeping() {
        let state = tempfile::tempdir().unwrap();
        claim_first_ask(state.path(), "recent").unwrap();
        let folder = state.path().join(PROMPTS_DIRECTORY);

        sweep_old(&folder, SystemTime::now());

        assert!(folder.join("recent").exists());
    }
}
