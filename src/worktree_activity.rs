//! When a worktree was last used, without running `git`: the most recent
//! modification date of the git index of the checkout, of its `logs/HEAD` and
//! of the session leases of the worktree. Only `stat` is called, and only on
//! plain files, so a FIFO or a symlink planted in place of one cannot stall
//! `ds ls`. An edit that touches no git command and no `ds` command is not
//! seen, and an editor or a git integration that refreshes the index moves
//! the date forward.

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::branch::git_directory_of;
use crate::kept_worktrees::utc_timestamp;
use crate::session_leases;
use crate::worktree_lock::WorktreeKey;

const INDEX_FILE: &str = "index";
const HEAD_LOG_FILE: &str = "logs/HEAD";

/// The last activity of the checkout at `checkout`, `None` when no file that
/// tells is readable.
pub fn last_activity(checkout: &Path, state_directory: &Path) -> Option<SystemTime> {
    let git_files = git_directory_of(checkout)
        .into_iter()
        .flat_map(|directory| {
            [
                modified_date(&directory.join(INDEX_FILE)),
                modified_date(&directory.join(HEAD_LOG_FILE)),
            ]
        });
    let lease = WorktreeKey::of(checkout)
        .and_then(|key| session_leases::last_written(state_directory, &key));
    git_files.flatten().chain(lease).max()
}

/// `moment` as an RFC 3339 UTC date, to the second.
pub fn rfc_3339(moment: SystemTime) -> String {
    let seconds = moment
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    utc_timestamp(seconds)
}

fn modified_date(path: &Path) -> Option<SystemTime> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() {
        return None;
    }
    metadata.modified().ok()
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::time::Duration;

    use pretty_assertions::assert_eq;

    use super::*;

    fn moment(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    fn touch(path: &Path, seconds: u64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let file = File::create(path).unwrap();
        file.set_modified(moment(seconds)).unwrap();
    }

    #[test]
    fn should_follow_a_touch_of_the_index() {
        let checkout = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        touch(&checkout.path().join(".git/index"), 1_000);
        touch(&checkout.path().join(".git/logs/HEAD"), 500);

        let before = last_activity(checkout.path(), state.path());
        touch(&checkout.path().join(".git/index"), 2_000);
        let after = last_activity(checkout.path(), state.path());

        assert_eq!(before, Some(moment(1_000)));
        assert_eq!(after, Some(moment(2_000)));
    }

    #[test]
    fn should_take_the_head_log_when_it_is_the_most_recent() {
        let checkout = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        touch(&checkout.path().join(".git/index"), 1_000);
        touch(&checkout.path().join(".git/logs/HEAD"), 3_000);

        assert_eq!(
            last_activity(checkout.path(), state.path()),
            Some(moment(3_000))
        );
    }

    #[test]
    fn should_give_nothing_when_no_file_is_readable() {
        let checkout = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();

        assert_eq!(last_activity(checkout.path(), state.path()), None);
    }

    #[test]
    fn should_ignore_an_index_that_is_not_a_plain_file() {
        let checkout = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(checkout.path().join(".git/index")).unwrap();

        assert_eq!(last_activity(checkout.path(), state.path()), None);
    }

    #[test]
    fn should_write_the_moment_as_an_rfc_3339_utc_date() {
        assert_eq!(rfc_3339(moment(1_765_856_000)), "2025-12-16T03:33:20Z");
    }
}
