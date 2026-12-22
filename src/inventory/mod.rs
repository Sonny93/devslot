//! The projects of the machine and their folders: worktrees, clones and what
//! is left of them, read again at each listing. It reads folders and small
//! files only: no git call, and no code of a repository is run.

mod files;
mod git_folder;
mod origin;
mod projects;
mod walk;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::instance_name::{path_hash, repository_name_from_common_dir};
use crate::project_setup::{SetupState, setup_state};
use crate::registry::record::normalize_path;

pub use files::holds_only_directories;
use files::is_real_directory;
pub(crate) use files::read_small_file;
use git_folder::{
    GitFolder, Repository, admin_directories_of, claimed_record_of, inspect, worktree_of_admin,
};
use projects::Projects;
use walk::{Budget, FoundFolder, MAX_ENTRIES, RootFolders, walk_around, walk_root};

const ID_LENGTH: usize = 16;

/// A stable name for a folder, for a client to act on it.
pub fn checkout_id(path: &Path) -> String {
    path_hash(path, ID_LENGTH)
}

/// Whether git knows nothing of `folder`: no repository, and no worktree of
/// one.
pub fn is_unknown_to_git(folder: &Path) -> bool {
    matches!(
        inspect(folder),
        GitFolder::None | GitFolder::Forgotten { .. }
    )
}

/// What a folder of a project is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckoutKind {
    /// A worktree of the repository, its main checkout included.
    Worktree,
    /// Another full repository with the same origin, lower in the tree.
    Clone,
    /// A folder of the worktrees root that git does not know.
    Leftover,
    /// A folder whose repository cannot be found or read: it may hold work.
    BrokenLink,
}

/// A folder of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundCheckout {
    /// What it is.
    pub kind: CheckoutKind,
    /// Where it is.
    pub path: PathBuf,
    /// The branch it is on, when git says.
    pub branch: Option<String>,
    /// The instance registered for it.
    pub instance: Option<String>,
    /// For a broken link only.
    pub repair: Option<Repair>,
}

/// Whether `git worktree repair` may be proposed for a broken link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Repair {
    /// Nothing shows that it could harm another worktree.
    Safe,
    /// It could take the record of this live worktree.
    TakesRecordOf(PathBuf),
    /// The `.git` file does not say which record git would take.
    Unclear,
}

/// A repository, or a name that folders without repository share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundProject {
    /// The folder name of the repository.
    pub name: String,
    /// The main checkout, or the folder that groups its remains.
    pub path: PathBuf,
    /// Whether another project has the same name.
    pub is_ambiguous: bool,
    /// Whether devslot is set up in it.
    pub state: Option<SetupState>,
    /// Its folders, the main checkout only when it is an instance.
    pub checkouts: Vec<FoundCheckout>,
}

/// Every project found, and whether some folders were left unread.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    /// By name, then by path.
    pub projects: Vec<FoundProject>,
    /// Whether the walk stopped at its bound.
    pub is_partial: bool,
}

/// A registered instance, as the registry knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownInstance {
    /// The instance name.
    pub name: String,
    /// Its checkout.
    pub path: PathBuf,
    /// The repository name stored with it.
    pub project: Option<String>,
}

/// Where to look.
#[derive(Debug, Clone, Copy)]
pub struct InventoryScope<'a> {
    /// The folder of the worktrees; its parent is walked for repositories.
    pub worktrees_root: Option<&'a Path>,
    /// The registered instances, whose repositories are looked at too.
    pub instances: &'a [KnownInstance],
}

/// Reads the folders of the machine.
pub fn collect(scope: &InventoryScope) -> Inventory {
    collect_within(scope, MAX_ENTRIES)
}

fn collect_within(scope: &InventoryScope, max_entries: usize) -> Inventory {
    let mut budgets = Budgets {
        around: Budget::new(max_entries),
        worktrees: Budget::new(max_entries),
    };
    let found = Found::read(scope, &mut budgets);
    let projects = found.assemble(scope);
    Inventory {
        projects,
        is_partial: budgets.around.is_exhausted() || budgets.worktrees.is_exhausted(),
    }
}

/// Apart, so that a large folder beside the worktrees cannot hide them.
struct Budgets {
    /// For the repositories around the worktrees root.
    around: Budget,
    /// For the worktrees root and the worktrees the repositories list.
    worktrees: Budget,
}

/// What the walks and the registry give, before it is put into projects.
#[derive(Default)]
struct Found {
    root: Option<PathBuf>,
    /// By common folder.
    repositories: BTreeMap<PathBuf, Repository>,
    /// The linked worktrees, each with its admin folder.
    worktrees: BTreeMap<PathBuf, (PathBuf, PathBuf)>,
    /// The folders git cannot vouch for.
    strays: Vec<FoundFolder>,
    bare_folders: Vec<PathBuf>,
}

impl Found {
    fn read(scope: &InventoryScope, budgets: &mut Budgets) -> Self {
        let mut found = Self::default();
        if let Some(configured) = scope.worktrees_root {
            found.walk(configured, budgets);
        }
        for instance in scope.instances {
            found.add_repository_of(&instance.path);
        }
        found.add_listed_worktrees(&mut budgets.worktrees);
        found
    }

    fn walk(&mut self, configured: &Path, budgets: &mut Budgets) {
        let root = std::fs::canonicalize(configured).ok();
        let base = configured
            .parent()
            .and_then(|parent| std::fs::canonicalize(parent).ok());
        if let Some(base) = base {
            let excluded = root.as_deref().unwrap_or(configured);
            for folder in walk_around(&base, excluded, &mut budgets.around) {
                self.add(folder);
            }
        }
        if let Some(root) = root {
            let RootFolders {
                checkouts,
                bare_folders,
            } = walk_root(&root, &mut budgets.worktrees);
            for folder in checkouts {
                self.add(folder);
            }
            self.bare_folders = bare_folders;
            self.root = Some(root);
        }
    }

    fn add(&mut self, folder: FoundFolder) {
        match &folder.git {
            GitFolder::Repository(repository) => self.add_repository(repository.clone()),
            GitFolder::Worktree {
                common_directory,
                admin_directory,
            } => {
                self.add_common_directory(common_directory);
                self.worktrees.insert(
                    folder.path.clone(),
                    (common_directory.clone(), admin_directory.clone()),
                );
            }
            GitFolder::Forgotten { common_directory } => {
                self.add_common_directory(common_directory);
                self.strays.push(folder);
            }
            GitFolder::Broken => self.strays.push(folder),
            GitFolder::None => {}
        }
    }

    fn add_repository_of(&mut self, checkout: &Path) {
        match inspect(checkout) {
            GitFolder::Repository(repository) => {
                let root = std::fs::canonicalize(&repository.root);
                let common = std::fs::canonicalize(&repository.common_directory);
                if let (Ok(root), Ok(common_directory)) = (root, common) {
                    self.add_repository(Repository {
                        common_directory,
                        root,
                        is_bare: repository.is_bare,
                    });
                }
            }
            GitFolder::Worktree {
                common_directory, ..
            } => self.add_common_directory(&common_directory),
            GitFolder::Forgotten { .. } | GitFolder::Broken | GitFolder::None => {}
        }
    }

    fn add_repository(&mut self, repository: Repository) {
        self.repositories
            .entry(repository.common_directory.clone())
            .or_insert(repository);
    }

    fn add_common_directory(&mut self, common_directory: &Path) {
        let is_bare = common_directory
            .file_name()
            .is_none_or(|name| name != ".git");
        let root = if is_bare {
            common_directory
        } else {
            common_directory.parent().unwrap_or(common_directory)
        };
        self.add_repository(Repository {
            common_directory: common_directory.to_path_buf(),
            root: root.to_path_buf(),
            is_bare,
        });
    }

    /// The worktrees each repository lists, wherever they are.
    fn add_listed_worktrees(&mut self, budget: &mut Budget) {
        for common_directory in self.repositories.keys() {
            let admin_directories = budget.entries_of(&admin_directories_of(common_directory));
            for admin_directory in admin_directories.iter().map(std::fs::DirEntry::path) {
                if !is_real_directory(&admin_directory) {
                    continue;
                }
                if let Some(worktree) = worktree_of_admin(&admin_directory) {
                    self.worktrees
                        .insert(worktree, (common_directory.clone(), admin_directory));
                }
            }
        }
    }

    fn assemble(self, scope: &InventoryScope) -> Vec<FoundProject> {
        let mut projects = Projects::of(&self.repositories);
        for (path, (common_directory, admin_directory)) in &self.worktrees {
            projects.add_worktree(common_directory, path, admin_directory);
        }
        for stray in &self.strays {
            projects.add_stray(stray, self.name_of(&stray.path, scope));
        }
        for folder in self
            .bare_folders
            .iter()
            .filter(|folder| !self.holds(folder))
        {
            projects.add_leftover(folder, self.name_of(folder, scope));
        }
        for instance in scope.instances {
            projects.add_instance(instance, |path| self.name_of(path, scope));
        }
        let mut projects = projects.finish(setup_state);
        let owners = self.record_owners();
        for checkout in projects
            .iter_mut()
            .flat_map(|project| &mut project.checkouts)
            .filter(|checkout| checkout.kind == CheckoutKind::BrokenLink)
        {
            checkout.repair = Some(repair_of(&checkout.path, &owners));
        }
        projects
    }

    /// The worktree of each record name found in the repositories.
    fn record_owners(&self) -> BTreeMap<&OsStr, &Path> {
        self.worktrees
            .iter()
            .filter_map(|(path, (_, admin_directory))| {
                Some((admin_directory.file_name()?, path.as_path()))
            })
            .collect()
    }

    /// Whether a checkout is inside `folder`.
    fn holds(&self, folder: &Path) -> bool {
        self.worktrees
            .keys()
            .chain(
                self.repositories
                    .values()
                    .map(|repository| &repository.root),
            )
            .any(|path| path.starts_with(folder))
    }

    /// The project a folder belongs to when git cannot tell: the one the
    /// registry stores, else the folder of the worktrees root it is under,
    /// else its own name.
    fn name_of(&self, folder: &Path, scope: &InventoryScope) -> ProjectName {
        let below_root = self
            .root
            .as_deref()
            .and_then(|root| Some((root, folder.strip_prefix(root).ok()?)))
            .and_then(|(root, relative)| {
                let first = relative.components().next()?;
                Some(root.join(first))
            });
        let group = below_root.unwrap_or_else(|| folder.to_path_buf());
        let stored = scope
            .instances
            .iter()
            .find(|instance| normalize_path(&instance.path) == normalize_path(folder))
            .and_then(|instance| instance.project.clone());
        ProjectName {
            name: stored.unwrap_or_else(|| repository_name_from_common_dir(&group)),
            path: group,
        }
    }
}

/// The name of a project, and the folder that stands for it when no repository
/// has that name.
struct ProjectName {
    name: String,
    path: PathBuf,
}

/// A repair run for a repository repoints the record of that name: it must
/// not be the one of another worktree, here or where the `.git` file points.
fn repair_of(folder: &Path, owners: &BTreeMap<&OsStr, &Path>) -> Repair {
    let Some(record) = claimed_record_of(folder) else {
        return Repair::Unclear;
    };
    let pointed_owner = worktree_of_admin(&record).filter(|owner| owner != folder);
    let found_owner = record
        .file_name()
        .and_then(|name| owners.get(name))
        .filter(|owner| **owner != folder)
        .map(|owner| owner.to_path_buf());
    pointed_owner
        .or(found_owner)
        .map_or(Repair::Safe, Repair::TakesRecordOf)
}

#[cfg(test)]
mod tests;
