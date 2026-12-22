//! When each case was last tried, so that a refusal that lasts costs one
//! attempt a minute. One empty file per worktree in
//! `<state dir>/worktrees/attempts/`, dated by its modification time.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::worktree_lock::{WorktreeKey, worktrees_directory};

const ATTEMPTS_DIRECTORY: &str = "attempts";
const ATTEMPT_INTERVAL: Duration = Duration::from_secs(60);

fn marker_path(state_directory: &Path, key: &WorktreeKey) -> PathBuf {
    worktrees_directory(state_directory)
        .join(ATTEMPTS_DIRECTORY)
        .join(key.file_stem())
}

/// Whether the worktree of `key` was not tried in the last minute. A date in
/// the future, after a clock change, does not hold the case back.
pub fn is_due(state_directory: &Path, key: &WorktreeKey, now: SystemTime) -> bool {
    std::fs::metadata(marker_path(state_directory, key))
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|last| now.duration_since(last).ok())
        .is_none_or(|elapsed| elapsed >= ATTEMPT_INTERVAL)
}

/// Notes an attempt at `now`. A marker that cannot be written only means the
/// case is tried again sooner.
pub fn mark(state_directory: &Path, key: &WorktreeKey, now: SystemTime) {
    let path = marker_path(state_directory, key);
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::File::create(&path))
        .and_then(|file| file.set_modified(now));
    if let Err(error) = written {
        eprintln!("ds: warning: could not note the attempt: {error}");
    }
}

#[cfg(test)]
mod tests {
    use std::time::UNIX_EPOCH;

    use super::*;

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[test]
    fn should_wait_a_minute_before_the_next_attempt_of_the_same_worktree_only() {
        let state = tempfile::tempdir().unwrap();
        let tried = WorktreeKey::of_registered(Path::new("/x/feat"));
        let other = WorktreeKey::of_registered(Path::new("/x/feat-2"));

        mark(state.path(), &tried, at(1_000));

        assert!(!is_due(state.path(), &tried, at(1_059)));
        assert!(is_due(state.path(), &tried, at(1_060)));
        assert!(is_due(state.path(), &other, at(1_001)));
    }
}
