//! The last landing of each repository, for `ds ls`. Kept in the state
//! folder, one file per repository under `<state dir>/worktrees/landed/`,
//! never in the git config of the branch, which goes away with it.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::instance_name::path_hash;
use crate::inventory::read_small_file;
use crate::session_records::is_hidden_character;
use crate::worktree_lock::worktrees_directory;

const LANDED_DIRECTORY: &str = "landed";
const FILE_NAME_LENGTH: usize = 32;
const MAX_FILE_BYTES: u64 = 4096;
const TEMP_EXTENSION_PREFIX: &str = "tmp-";
const TIME_PREFIX: &str = "time=";
const BRANCH_PREFIX: &str = "branch=";
const TARGET_PREFIX: &str = "target=";
const BASE_PREFIX: &str = "base=";
const REMOTE_BRANCH_PREFIX: &str = "remote-branch=";

/// What a landing did, in the words of its `land:` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastLanding {
    /// When, in seconds since the Unix epoch.
    pub landed_at: u64,
    /// The branch that was landed.
    pub branch: String,
    /// The base it was landed on.
    pub target: String,
    /// What became of the base on the remote.
    pub base: String,
    /// What became of the branch on the remote.
    pub remote_branch: String,
}

impl LastLanding {
    /// The seconds since the Unix epoch of `moment`.
    pub fn seconds_of(moment: SystemTime) -> u64 {
        moment
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs())
    }

    fn to_text(&self) -> String {
        format!(
            "{TIME_PREFIX}{}\n{BRANCH_PREFIX}{}\n{TARGET_PREFIX}{}\n{BASE_PREFIX}{}\n{REMOTE_BRANCH_PREFIX}{}\n",
            self.landed_at, self.branch, self.target, self.base, self.remote_branch
        )
    }

    fn from_text(text: &str) -> Option<Self> {
        let value_of = |prefix: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(prefix))
                .filter(|value| !value.chars().any(is_hidden_character))
                .map(str::to_owned)
        };
        Some(Self {
            landed_at: value_of(TIME_PREFIX)?.parse().ok()?,
            branch: value_of(BRANCH_PREFIX)?,
            target: value_of(TARGET_PREFIX)?,
            base: value_of(BASE_PREFIX)?,
            remote_branch: value_of(REMOTE_BRANCH_PREFIX)?,
        })
    }
}

fn file_of(state_directory: &Path, repository_root: &Path) -> PathBuf {
    let root =
        std::fs::canonicalize(repository_root).unwrap_or_else(|_| repository_root.to_path_buf());
    worktrees_directory(state_directory)
        .join(LANDED_DIRECTORY)
        .join(path_hash(&root, FILE_NAME_LENGTH))
}

/// Replaces what is kept for the repository whose main checkout is at
/// `repository_root`. Written atomically: a temporary file, then a rename.
pub fn record(
    state_directory: &Path,
    repository_root: &Path,
    landing: &LastLanding,
) -> std::io::Result<()> {
    let path = file_of(state_directory, repository_root);
    std::fs::create_dir_all(worktrees_directory(state_directory).join(LANDED_DIRECTORY))?;
    let temp = path.with_extension(format!("{TEMP_EXTENSION_PREFIX}{}", std::process::id()));
    let mut file = std::fs::File::create(&temp)?;
    file.write_all(landing.to_text().as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&temp, path)
}

/// The last landing of the repository whose main checkout is at
/// `repository_root`; `None` when there is none or it cannot be read.
pub fn read(state_directory: &Path, repository_root: &Path) -> Option<LastLanding> {
    let text = read_small_file(&file_of(state_directory, repository_root), MAX_FILE_BYTES)?;
    LastLanding::from_text(&text)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn landing(branch: &str) -> LastLanding {
        LastLanding {
            landed_at: 1_800_000_000,
            branch: branch.to_owned(),
            target: "main".to_owned(),
            base: "pushed".to_owned(),
            remote_branch: "kept(network)".to_owned(),
        }
    }

    #[test]
    fn should_keep_the_latest_landing_of_each_repository_apart() {
        let state = tempfile::tempdir().unwrap();
        record(state.path(), Path::new("/code/app"), &landing("first")).unwrap();
        record(state.path(), Path::new("/code/other"), &landing("other")).unwrap();

        record(state.path(), Path::new("/code/app"), &landing("second")).unwrap();

        assert_eq!(
            read(state.path(), Path::new("/code/app")),
            Some(landing("second"))
        );
        assert_eq!(
            read(state.path(), Path::new("/code/other")),
            Some(landing("other"))
        );
    }

    #[test]
    fn should_read_nothing_when_no_landing_was_kept() {
        let state = tempfile::tempdir().unwrap();

        assert_eq!(read(state.path(), Path::new("/code/app")), None);
    }
}
