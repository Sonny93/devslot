//! The bounded walk of the folders: around the worktrees root for the
//! repositories, inside it for the worktrees and what is left of them. It
//! enters no repository, follows no link and stays on its disk.

use std::collections::VecDeque;
use std::fs::{self, DirEntry};
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use super::files::is_same_entry;
use super::git_folder::{GitFolder, inspect};

/// How deep below the parent of the worktrees root a repository is looked for.
const MAX_DEPTH: usize = 3;
/// The most folder entries one inventory reads.
pub(super) const MAX_ENTRIES: usize = 20_000;
const SKIPPED_NAMES: [&str; 2] = [".git", "node_modules"];

/// What is left to read, so that a huge tree cannot stall a listing.
#[derive(Debug)]
pub(super) struct Budget {
    remaining: usize,
    is_exhausted: bool,
}

impl Budget {
    pub(super) fn new(entries: usize) -> Self {
        Self {
            remaining: entries,
            is_exhausted: false,
        }
    }

    /// Whether something was left unread.
    pub(super) fn is_exhausted(&self) -> bool {
        self.is_exhausted
    }

    /// The entries of `folder`, as many as the budget still allows.
    pub(super) fn entries_of(&mut self, folder: &Path) -> Vec<DirEntry> {
        let Ok(read) = fs::read_dir(folder) else {
            return Vec::new();
        };
        let mut entries = Vec::new();
        for entry in read.flatten() {
            if self.remaining == 0 {
                self.is_exhausted = true;
                break;
            }
            self.remaining -= 1;
            entries.push(entry);
        }
        entries
    }

    /// The folders of `folder` that are on its disk, links left out, by name.
    fn folders_of(&mut self, folder: &Path) -> Vec<PathBuf> {
        let Ok(disk) = fs::metadata(folder).map(|metadata| metadata.dev()) else {
            return Vec::new();
        };
        let mut folders: Vec<PathBuf> = self
            .entries_of(folder)
            .into_iter()
            .filter(|entry| !SKIPPED_NAMES.iter().any(|name| entry.file_name() == *name))
            .filter(|entry| {
                entry
                    .metadata()
                    .is_ok_and(|metadata| metadata.is_dir() && metadata.dev() == disk)
            })
            .map(|entry| entry.path())
            .collect();
        folders.sort();
        folders
    }
}

/// A folder git has something to say about.
#[derive(Debug)]
pub(super) struct FoundFolder {
    pub(super) path: PathBuf,
    pub(super) git: GitFolder,
}

impl FoundFolder {
    fn of(path: &Path) -> Option<Self> {
        let git = inspect(path);
        (git != GitFolder::None).then(|| Self {
            path: path.to_path_buf(),
            git,
        })
    }
}

/// The repositories and worktrees below `base`, the worktrees root aside,
/// breadth first so that the bound cuts the deepest folders.
pub(super) fn walk_around(
    base: &Path,
    worktrees_root: &Path,
    budget: &mut Budget,
) -> Vec<FoundFolder> {
    if let Some(found) = FoundFolder::of(base) {
        return vec![found];
    }
    let mut found = Vec::new();
    let mut queue = VecDeque::from([(base.to_path_buf(), 0)]);
    while let Some((folder, depth)) = queue.pop_front() {
        for child in budget.folders_of(&folder) {
            if is_same_entry(&child, worktrees_root) {
                continue;
            }
            match FoundFolder::of(&child) {
                Some(folder) => found.push(folder),
                None if depth + 1 < MAX_DEPTH => queue.push_back((child, depth + 1)),
                None => {}
            }
        }
    }
    found
}

/// What the worktrees root holds, as `<root>/<project>/<name>`.
#[derive(Debug, Default)]
pub(super) struct RootFolders {
    /// The folders that have something of git.
    pub(super) checkouts: Vec<FoundFolder>,
    /// The folders where a worktree would be that have nothing of git.
    pub(super) bare_folders: Vec<PathBuf>,
}

pub(super) fn walk_root(root: &Path, budget: &mut Budget) -> RootFolders {
    let mut folders = RootFolders::default();
    for child in budget.folders_of(root) {
        match FoundFolder::of(&child) {
            Some(checkout) => folders.checkouts.push(checkout),
            None => walk_project_folder(&child, budget, &mut folders),
        }
    }
    folders
}

/// A folder that only groups worktrees, such as `feat/` for a worktree called
/// `feat/auth`, is not one of them.
fn walk_project_folder(project: &Path, budget: &mut Budget, folders: &mut RootFolders) {
    for child in budget.folders_of(project) {
        if let Some(checkout) = FoundFolder::of(&child) {
            folders.checkouts.push(checkout);
            continue;
        }
        let nested: Vec<FoundFolder> = budget
            .folders_of(&child)
            .iter()
            .filter_map(|folder| FoundFolder::of(folder))
            .collect();
        if !nested.is_empty() {
            folders.checkouts.extend(nested);
        } else if !budget.is_exhausted() {
            folders.bare_folders.push(child);
        }
    }
}
