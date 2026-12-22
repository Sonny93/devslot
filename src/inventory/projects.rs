//! Putting the folders into projects: one per repository, the clones with the
//! repository they copy.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::instance_name::repository_name_from_common_dir;
use crate::project_setup::SetupState;
use crate::registry::record::normalize_path;

use super::git_folder::{GitFolder, Repository, branch_of, inspect};
use super::origin::{OriginKey, origin_of};
use super::walk::FoundFolder;
use super::{CheckoutKind, FoundCheckout, FoundProject, KnownInstance, ProjectName};

struct Project {
    name: String,
    path: PathBuf,
    /// `None` for a name that folders without repository share.
    main: Option<Repository>,
    checkouts: BTreeMap<PathBuf, FoundCheckout>,
}

/// The projects being filled.
pub(super) struct Projects {
    entries: Vec<Project>,
    /// The project of each repository, by common folder.
    of_repository: BTreeMap<PathBuf, usize>,
    /// The projects that have a repository, by name.
    of_name: BTreeMap<String, Vec<usize>>,
    /// The projects without repository, by the folder that stands for them.
    of_group: BTreeMap<PathBuf, usize>,
}

impl Projects {
    /// One project per repository, those of the same origin lower in the tree
    /// being clones of the higher one.
    pub(super) fn of(repositories: &BTreeMap<PathBuf, Repository>) -> Self {
        let mut projects = Self {
            entries: Vec::new(),
            of_repository: BTreeMap::new(),
            of_name: BTreeMap::new(),
            of_group: BTreeMap::new(),
        };
        for family in families(repositories) {
            projects.add_family(&family);
        }
        projects
    }

    fn add_family(&mut self, family: &[&Repository]) {
        let depth_of = |repository: &&Repository| repository.root.components().count();
        let Some(highest) = family.iter().map(depth_of).min() else {
            return;
        };
        let (originals, clones): (Vec<&&Repository>, Vec<&&Repository>) = family
            .iter()
            .partition(|repository| depth_of(repository) == highest);
        for original in &originals {
            self.add_project(original);
        }
        // Reversed: of two originals of one name, the first one stays.
        let original_of_name: BTreeMap<String, &Repository> = originals
            .iter()
            .rev()
            .map(|original| (name_of(original), **original))
            .collect();
        for clone in clones {
            let original = original_of_name
                .get(&name_of(clone))
                .or_else(|| originals.first().map(|original| &**original));
            if let Some(original) = original {
                self.add_clone(&original.common_directory, clone);
            }
        }
    }

    fn add_project(&mut self, repository: &Repository) {
        self.of_repository
            .insert(repository.common_directory.clone(), self.entries.len());
        self.of_name
            .entry(name_of(repository))
            .or_default()
            .push(self.entries.len());
        self.entries.push(Project {
            name: name_of(repository),
            path: repository.root.clone(),
            main: Some(repository.clone()),
            checkouts: BTreeMap::new(),
        });
    }

    fn add_clone(&mut self, original: &Path, clone: &Repository) {
        let Some(&index) = self.of_repository.get(original) else {
            return;
        };
        self.of_repository
            .insert(clone.common_directory.clone(), index);
        self.insert(
            index,
            FoundCheckout {
                kind: CheckoutKind::Clone,
                path: clone.root.clone(),
                branch: branch_of(&clone.common_directory),
                instance: None,
                repair: None,
            },
        );
    }

    pub(super) fn add_worktree(
        &mut self,
        common_directory: &Path,
        path: &Path,
        admin_directory: &Path,
    ) {
        let Some(&index) = self.of_repository.get(common_directory) else {
            return;
        };
        self.insert(
            index,
            FoundCheckout {
                kind: CheckoutKind::Worktree,
                path: path.to_path_buf(),
                branch: branch_of(admin_directory),
                instance: None,
                repair: None,
            },
        );
    }

    pub(super) fn add_stray(&mut self, stray: &FoundFolder, name: ProjectName) {
        let (kind, known) = match &stray.git {
            GitFolder::Forgotten { common_directory } => (
                CheckoutKind::Leftover,
                self.of_repository.get(common_directory).copied(),
            ),
            _ => (CheckoutKind::BrokenLink, None),
        };
        let index = known.unwrap_or_else(|| self.index_named(name));
        self.insert(index, stray_checkout(kind, &stray.path));
    }

    pub(super) fn add_leftover(&mut self, folder: &Path, name: ProjectName) {
        let index = self.index_named(name);
        self.insert(index, stray_checkout(CheckoutKind::Leftover, folder));
    }

    /// Names the instance of its folder, or adds the folder: every instance
    /// is in one project.
    pub(super) fn add_instance(
        &mut self,
        instance: &KnownInstance,
        name_of_folder: impl FnOnce(&Path) -> ProjectName,
    ) {
        let path = std::fs::canonicalize(&instance.path)
            .unwrap_or_else(|_| normalize_path(&instance.path));
        if let Some(checkout) = self
            .entries
            .iter_mut()
            .find_map(|project| project.checkouts.get_mut(&path))
        {
            checkout.instance = Some(instance.name.clone());
            return;
        }
        let main = self
            .entries
            .iter()
            .position(|project| project.main.is_some() && project.path == path);
        let checkout = match main.and_then(|index| self.entries[index].main.as_ref()) {
            Some(repository) => FoundCheckout {
                kind: CheckoutKind::Worktree,
                path: path.clone(),
                branch: branch_of(&repository.common_directory),
                instance: Some(instance.name.clone()),
                repair: None,
            },
            None => FoundCheckout {
                instance: Some(instance.name.clone()),
                ..stray_checkout(unknown_kind(&path), &path)
            },
        };
        let index = main.unwrap_or_else(|| {
            let mut name = name_of_folder(&path);
            if let Some(project) = &instance.project {
                name.name.clone_from(project);
            }
            self.index_named(name)
        });
        self.insert(index, checkout);
    }

    /// The only repository with that name, else the group of the folder: a
    /// folder is never given to one of two repositories by chance.
    fn index_named(&mut self, name: ProjectName) -> usize {
        if let Some(&[index]) = self.of_name.get(&name.name).map(Vec::as_slice) {
            return index;
        }
        if let Some(&index) = self.of_group.get(&name.path) {
            return index;
        }
        self.of_group.insert(name.path.clone(), self.entries.len());
        self.entries.push(Project {
            name: name.name,
            path: name.path,
            main: None,
            checkouts: BTreeMap::new(),
        });
        self.entries.len() - 1
    }

    fn insert(&mut self, index: usize, checkout: FoundCheckout) {
        self.entries[index]
            .checkouts
            .insert(checkout.path.clone(), checkout);
    }

    /// The projects in order, each with its state.
    pub(super) fn finish(
        self,
        state_of: impl Fn(&Path) -> Option<SetupState>,
    ) -> Vec<FoundProject> {
        let mut names: BTreeMap<String, usize> = BTreeMap::new();
        for project in &self.entries {
            *names.entry(project.name.clone()).or_default() += 1;
        }
        let mut projects: Vec<FoundProject> = self
            .entries
            .into_iter()
            .map(|project| {
                let mut checkouts: Vec<FoundCheckout> = project.checkouts.into_values().collect();
                checkouts.sort_by_key(|checkout| (checkout.kind, checkout.path != project.path));
                FoundProject {
                    is_ambiguous: names.get(&project.name).is_some_and(|count| *count > 1),
                    state: state_of(&project.path),
                    name: project.name,
                    path: project.path,
                    checkouts,
                }
            })
            .collect();
        projects.sort_by(|left, right| (&left.name, &left.path).cmp(&(&right.name, &right.path)));
        projects
    }
}

/// The repositories by origin; one without origin is alone.
fn families(repositories: &BTreeMap<PathBuf, Repository>) -> Vec<Vec<&Repository>> {
    let mut by_origin: BTreeMap<OriginKey, Vec<&Repository>> = BTreeMap::new();
    let mut alone = Vec::new();
    for repository in repositories.values() {
        match origin_of(&repository.common_directory) {
            Some(origin) => by_origin.entry(origin).or_default().push(repository),
            None => alone.push(vec![repository]),
        }
    }
    by_origin.into_values().chain(alone).collect()
}

fn name_of(repository: &Repository) -> String {
    repository_name_from_common_dir(&repository.common_directory)
}

fn stray_checkout(kind: CheckoutKind, path: &Path) -> FoundCheckout {
    FoundCheckout {
        kind,
        path: path.to_path_buf(),
        branch: None,
        instance: None,
        repair: None,
    }
}

/// What a registered folder is when no walk found it.
fn unknown_kind(path: &Path) -> CheckoutKind {
    match inspect(path) {
        GitFolder::Broken => CheckoutKind::BrokenLink,
        GitFolder::Forgotten { .. } => CheckoutKind::Leftover,
        GitFolder::None | GitFolder::Repository(_) | GitFolder::Worktree { .. } => {
            CheckoutKind::Worktree
        }
    }
}
