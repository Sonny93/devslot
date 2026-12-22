//! The branch a checkout is on, read from its `HEAD` file: no git call, and
//! only small regular files are read, so a FIFO planted as `.git` or as the
//! `gitdir` of a linked worktree cannot stall `ds ls`.

use std::fs::{self, OpenOptions};
use std::io::Read as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};

use crate::session_records::is_hidden_character;

const MAX_FILE_BYTES: u64 = 1024;
const MAX_BRANCH_CHARACTERS: usize = 200;
const GIT_ENTRY: &str = ".git";
const HEAD_FILE: &str = "HEAD";
const GITDIR_PREFIX: &str = "gitdir:";
const BRANCH_PREFIX: &str = "ref: refs/heads/";

/// The short name of the branch `checkout` is on; `None` when `HEAD` is
/// detached, unreadable or there is no git entry.
pub fn current_branch(checkout: &Path) -> Option<String> {
    let git_directory = git_directory_of(checkout)?;
    let head = read_small_file(&git_directory.join(HEAD_FILE))?;
    branch_name_of(&head)
}

/// The git folder of `checkout`: its `.git` folder, or the one its `.git` file
/// points to (a linked worktree). Read without running git.
pub fn git_directory_of(checkout: &Path) -> Option<PathBuf> {
    let entry = checkout.join(GIT_ENTRY);
    let metadata = fs::metadata(&entry).ok()?;
    if metadata.is_dir() {
        return Some(entry);
    }
    let text = read_small_file(&entry)?;
    let target = text.lines().next()?.strip_prefix(GITDIR_PREFIX)?.trim();
    if target.is_empty() {
        return None;
    }
    Some(checkout.join(target))
}

pub(crate) fn branch_name_of(head: &str) -> Option<String> {
    let name = head.lines().next()?.strip_prefix(BRANCH_PREFIX)?.trim_end();
    if name.is_empty() || name.chars().any(is_hidden_character) {
        return None;
    }
    Some(name.chars().take(MAX_BRANCH_CHARACTERS).collect())
}

fn read_small_file(path: &Path) -> Option<String> {
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(non_blocking_flag())
        .open(path)
        .ok()?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if u64::try_from(bytes.len()).is_ok_and(|length| length > MAX_FILE_BYTES) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn non_blocking_flag() -> i32 {
    i32::try_from(rustix::fs::OFlags::NONBLOCK.bits()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use pretty_assertions::assert_eq;

    use super::*;

    fn checkout_with_head(head: &str) -> tempfile::TempDir {
        let checkout = tempfile::tempdir().unwrap();
        fs::create_dir(checkout.path().join(".git")).unwrap();
        fs::write(checkout.path().join(".git/HEAD"), head).unwrap();
        checkout
    }

    #[test]
    fn should_read_the_branch_of_a_main_checkout() {
        let checkout = checkout_with_head("ref: refs/heads/feat/auth\n");

        assert_eq!(
            current_branch(checkout.path()),
            Some("feat/auth".to_owned())
        );
    }

    #[test]
    fn should_follow_the_gitdir_file_of_a_linked_worktree() {
        let base = tempfile::tempdir().unwrap();
        let git_directory = base.path().join("main/.git/worktrees/feat");
        fs::create_dir_all(&git_directory).unwrap();
        fs::write(git_directory.join("HEAD"), "ref: refs/heads/feat\n").unwrap();
        let worktree = base.path().join("feat");
        fs::create_dir(&worktree).unwrap();
        fs::write(
            worktree.join(".git"),
            format!("gitdir: {}\n", git_directory.display()),
        )
        .unwrap();

        assert_eq!(current_branch(&worktree), Some("feat".to_owned()));
    }

    #[test]
    fn should_follow_a_relative_gitdir() {
        let base = tempfile::tempdir().unwrap();
        fs::create_dir_all(base.path().join("admin")).unwrap();
        fs::write(base.path().join("admin/HEAD"), "ref: refs/heads/rel\n").unwrap();
        fs::write(base.path().join(".git"), "gitdir: admin\n").unwrap();

        assert_eq!(current_branch(base.path()), Some("rel".to_owned()));
    }

    #[test]
    fn should_give_no_branch_when_head_is_detached() {
        let checkout = checkout_with_head("3f2a9c1d4b5e6f708192a3b4c5d6e7f8091a2b3c\n");

        assert_eq!(current_branch(checkout.path()), None);
    }

    #[test]
    fn should_give_no_branch_when_there_is_no_git_entry() {
        let folder = tempfile::tempdir().unwrap();

        assert_eq!(current_branch(folder.path()), None);
    }

    #[test]
    fn should_give_no_branch_when_head_is_larger_than_the_bound() {
        let checkout = checkout_with_head(&format!("ref: refs/heads/{}", "a".repeat(2_000)));

        assert_eq!(current_branch(checkout.path()), None);
    }

    #[test]
    fn should_give_no_branch_when_the_name_holds_a_control_character() {
        let checkout = checkout_with_head("ref: refs/heads/a\u{1b}[31mb\n");

        assert_eq!(current_branch(checkout.path()), None);
    }

    #[test]
    fn should_give_no_branch_when_the_name_holds_a_bidirectional_override() {
        let checkout = checkout_with_head("ref: refs/heads/a\u{202E}b\n");

        assert_eq!(current_branch(checkout.path()), None);
    }

    #[test]
    fn should_cut_a_very_long_branch_name() {
        let checkout = checkout_with_head(&format!("ref: refs/heads/{}\n", "b".repeat(500)));

        assert_eq!(
            current_branch(checkout.path()).map(|name| name.chars().count()),
            Some(MAX_BRANCH_CHARACTERS)
        );
    }

    #[test]
    fn should_not_block_when_the_gitdir_points_to_a_fifo() {
        let base = tempfile::tempdir().unwrap();
        let fifo = base.path().join("fifo");
        Command::new("mkfifo").arg(&fifo).status().unwrap();
        fs::write(
            base.path().join(".git"),
            format!("gitdir: {}\n", fifo.display()),
        )
        .unwrap();

        assert_eq!(current_branch(base.path()), None);
    }

    #[test]
    fn should_not_block_when_the_git_entry_is_a_fifo() {
        let base = tempfile::tempdir().unwrap();
        Command::new("mkfifo")
            .arg(base.path().join(".git"))
            .status()
            .unwrap();

        assert_eq!(current_branch(base.path()), None);
    }

    #[test]
    fn should_not_block_when_head_is_a_fifo() {
        let checkout = tempfile::tempdir().unwrap();
        fs::create_dir(checkout.path().join(".git")).unwrap();
        Command::new("mkfifo")
            .arg(checkout.path().join(".git/HEAD"))
            .status()
            .unwrap();

        assert_eq!(current_branch(checkout.path()), None);
    }
}
