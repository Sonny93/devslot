//! What a folder is for git, read from its files alone: no git call, and
//! nothing of the repository is run.

use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::branch::branch_name_of;

use super::files::{is_real_directory, is_regular_file, is_same_entry, read_small_file};

const GIT_ENTRY: &str = ".git";
const HEAD_FILE: &str = "HEAD";
const OBJECTS_DIRECTORY: &str = "objects";
const REFERENCES_DIRECTORY: &str = "refs";
const COMMON_DIRECTORY_FILE: &str = "commondir";
const BACK_LINK_FILE: &str = "gitdir";
const WORKTREES_DIRECTORY: &str = "worktrees";
const POINTER_PREFIX: &str = "gitdir:";
const MAX_POINTER_BYTES: u64 = 4096;
const MAX_HEAD_BYTES: u64 = 1024;

/// A repository: where git keeps it, and its main checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Repository {
    /// The folder shared by every checkout of the repository.
    pub(super) common_directory: PathBuf,
    /// The main checkout; the repository folder itself when it is bare.
    pub(super) root: PathBuf,
    pub(super) is_bare: bool,
}

/// What the `.git` of a folder says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum GitFolder {
    /// Nothing of git.
    None,
    /// A main checkout or a bare repository.
    Repository(Repository),
    /// A linked worktree whose `.git` and admin folder name each other.
    Worktree {
        common_directory: PathBuf,
        admin_directory: PathBuf,
    },
    /// A readable repository that no longer knows the folder.
    Forgotten { common_directory: PathBuf },
    /// Anything doubtful: the repository moved or missing, a disk absent, a
    /// file that cannot be read. The folder may hold work.
    Broken,
}

pub(super) fn inspect(folder: &Path) -> GitFolder {
    let entry = folder.join(GIT_ENTRY);
    match std::fs::symlink_metadata(&entry) {
        Ok(metadata) if metadata.is_dir() => inspect_git_directory(folder, entry),
        Ok(metadata) if metadata.is_file() => inspect_pointer(folder, &entry),
        Err(error) if error.kind() == ErrorKind::NotFound => inspect_bare(folder),
        _ => GitFolder::Broken,
    }
}

/// The branch `HEAD` of `git_directory` names, `None` when detached.
pub(super) fn branch_of(git_directory: &Path) -> Option<String> {
    branch_name_of(&read_small_file(
        &git_directory.join(HEAD_FILE),
        MAX_HEAD_BYTES,
    )?)
}

/// The path a one-line file of git holds, taken from `base` when relative.
pub(super) fn read_path(file: &Path, base: &Path) -> Option<PathBuf> {
    let text = read_small_file(file, MAX_POINTER_BYTES)?;
    let target = text.lines().next()?.trim();
    (!target.is_empty()).then(|| base.join(target))
}

/// The worktree the admin folder names, when its `.git` names the folder back.
pub(super) fn worktree_of_admin(admin_directory: &Path) -> Option<PathBuf> {
    let git_file = read_path(&admin_directory.join(BACK_LINK_FILE), admin_directory)?;
    if git_file.file_name().is_none_or(|name| name != GIT_ENTRY) {
        return None;
    }
    let folder = git_file.parent()?;
    match inspect(folder) {
        GitFolder::Worktree {
            admin_directory: named,
            ..
        } if is_same_entry(&named, admin_directory) => std::fs::canonicalize(folder).ok(),
        _ => None,
    }
}

pub(super) fn admin_directories_of(common_directory: &Path) -> PathBuf {
    common_directory.join(WORKTREES_DIRECTORY)
}

fn is_git_directory(directory: &Path) -> bool {
    is_regular_file(&directory.join(HEAD_FILE))
        && is_real_directory(&directory.join(OBJECTS_DIRECTORY))
}

fn inspect_git_directory(folder: &Path, git_directory: PathBuf) -> GitFolder {
    if !is_git_directory(&git_directory) {
        return GitFolder::Broken;
    }
    GitFolder::Repository(Repository {
        common_directory: git_directory,
        root: folder.to_path_buf(),
        is_bare: false,
    })
}

fn inspect_bare(folder: &Path) -> GitFolder {
    if !is_git_directory(folder) || !is_real_directory(&folder.join(REFERENCES_DIRECTORY)) {
        return GitFolder::None;
    }
    GitFolder::Repository(Repository {
        common_directory: folder.to_path_buf(),
        root: folder.to_path_buf(),
        is_bare: true,
    })
}

fn inspect_pointer(folder: &Path, entry: &Path) -> GitFolder {
    let Some(admin_directory) = read_pointer(folder, entry) else {
        return GitFolder::Broken;
    };
    match std::fs::symlink_metadata(&admin_directory) {
        Ok(metadata) if metadata.is_dir() => inspect_admin(folder, entry, admin_directory),
        Err(error) if error.kind() == ErrorKind::NotFound => inspect_unknown(&admin_directory),
        _ => GitFolder::Broken,
    }
}

fn read_pointer(folder: &Path, entry: &Path) -> Option<PathBuf> {
    let text = read_small_file(entry, MAX_POINTER_BYTES)?;
    let target = text.lines().next()?.strip_prefix(POINTER_PREFIX)?.trim();
    (!target.is_empty()).then(|| folder.join(target))
}

fn inspect_admin(folder: &Path, entry: &Path, admin_directory: PathBuf) -> GitFolder {
    let back_link = admin_directory.join(BACK_LINK_FILE);
    let common_file = admin_directory.join(COMMON_DIRECTORY_FILE);
    let is_separate_git_directory = !back_link.exists() && !common_file.exists();
    if is_separate_git_directory {
        return inspect_git_directory(folder, admin_directory);
    }
    let is_named_back = read_path(&back_link, &admin_directory)
        .is_some_and(|git_file| is_same_entry(&git_file, entry));
    let common_directory = read_path(&common_file, &admin_directory)
        .and_then(|path| std::fs::canonicalize(path).ok())
        .filter(|path| is_git_directory(path));
    match common_directory {
        Some(common_directory)
            if is_named_back && is_record_of(&admin_directory, &common_directory) =>
        {
            GitFolder::Worktree {
                common_directory,
                admin_directory,
            }
        }
        _ => GitFolder::Broken,
    }
}

/// Whether the repository itself keeps this admin folder: any folder can hold
/// files that name each other and point at a repository.
fn is_record_of(admin_directory: &Path, common_directory: &Path) -> bool {
    std::fs::canonicalize(admin_directory).is_ok_and(|directory| {
        directory
            .parent()
            .is_some_and(|parent| is_same_entry(parent, &admin_directories_of(common_directory)))
    })
}

/// The record the `.git` of a linked worktree names, there or not, only when
/// the file says nothing git could read differently: one line that ends in
/// `worktrees/<name>`.
pub(super) fn claimed_record_of(folder: &Path) -> Option<PathBuf> {
    let text = read_small_file(&folder.join(GIT_ENTRY), MAX_POINTER_BYTES)?;
    let target = text
        .trim_end_matches(['\n', '\r'])
        .strip_prefix(POINTER_PREFIX)?
        .strip_prefix(' ')?;
    // git stops at a NUL byte, and takes what follows the last `/` as the name.
    if target.trim() != target || target.chars().any(char::is_control) {
        return None;
    }
    let written_name = target.rsplit('/').next()?;
    let record = folder.join(target);
    let is_in_worktrees = record
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name == WORKTREES_DIRECTORY);
    let is_named_as_written = record.file_name() == Some(OsStr::new(written_name));
    (is_in_worktrees && is_named_as_written).then_some(record)
}

/// An admin folder that does not exist: the folder is forgotten only when the
/// repository that held it is there and readable.
fn inspect_unknown(admin_directory: &Path) -> GitFolder {
    let common_directory = admin_directory
        .parent()
        .filter(|parent| {
            parent
                .file_name()
                .is_some_and(|name| name == WORKTREES_DIRECTORY)
        })
        .and_then(Path::parent)
        .filter(|common| is_git_directory(common))
        .and_then(|common| std::fs::canonicalize(common).ok());
    common_directory.map_or(GitFolder::Broken, |common_directory| GitFolder::Forgotten {
        common_directory,
    })
}
