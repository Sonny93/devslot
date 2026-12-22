//! `git status` on a repository nobody may have reviewed. Git runs the clean
//! filter a repository configures for itself while it compares files, so the
//! filters of its own configuration, and of its submodules, are emptied first.
//! The filters the user configured stay. What cannot be emptied for sure (a
//! filter name that is no text, a submodule whose files are elsewhere) fails
//! the examination.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::checkout::{
    CheckoutError, NO_LAZY_FETCH, git_failure, run_git_with_environment, run_git_within,
};

const NO_MATCH_EXIT_CODE: i32 = 1;
const FILTER_KEYS_PATTERN: &str = r"^(filter|lfs\.extension)\..*\.(clean|process)$";
const REPOSITORY_SCOPES: [&[u8]; 2] = [b"local", b"worktree"];
const SUBMODULE_MODE: &[u8] = b"160000 ";
const EMPTY_VARIABLE: &str = "DEVSLOT_EMPTY_VALUE";
const FALSE_VARIABLE: &str = "DEVSLOT_FALSE_VALUE";
const STATUS_ARGUMENTS: [&str; 5] = [
    "--no-optional-locks",
    "status",
    "--porcelain",
    "--untracked-files=normal",
    "--ignore-submodules=none",
];

/// How long the next git call may take; asked before each one, so that a
/// deadline covers them all together.
pub(crate) type Timeout<'a> = &'a dyn Fn() -> Result<Duration, CheckoutError>;

pub(crate) struct Examination {
    /// The output of `git status --porcelain`.
    pub status: Vec<u8>,
    /// The files on disk git is told not to look at (`--assume-unchanged`,
    /// `--skip-worktree`): an edit there shows in no status.
    pub hidden_file_count: usize,
}

/// Looks for the work `worktree` holds. The status shows untracked files and
/// submodule changes whatever the configuration hides, and runs no filter of
/// the repository.
pub(crate) fn examine_worktree(
    worktree: &Path,
    timeout: Timeout,
) -> Result<Examination, CheckoutError> {
    let repositories = read_repositories(worktree, timeout)?;
    let mut arguments: Vec<String> = repositories
        .filters
        .iter()
        .flat_map(|filter| overrides_of(filter))
        .collect();
    arguments.extend(STATUS_ARGUMENTS.map(str::to_owned));
    let environment = [
        NO_LAZY_FETCH,
        (EMPTY_VARIABLE, ""),
        (FALSE_VARIABLE, "false"),
    ];
    let output = run_git_with_environment(worktree, arguments, &environment, timeout()?)?;
    if !output.status.success() {
        return Err(git_failure("status", &output));
    }
    Ok(Examination {
        status: output.stdout,
        hidden_file_count: repositories.hidden_files.len(),
    })
}

/// `--config-env` rather than `-c`: it takes a filter whose name holds `=`, and
/// git passes it on to the status of each submodule.
fn overrides_of(filter: &str) -> [String; 3] {
    [
        format!("--config-env={filter}.clean={EMPTY_VARIABLE}"),
        format!("--config-env={filter}.process={EMPTY_VARIABLE}"),
        format!("--config-env={filter}.required={FALSE_VARIABLE}"),
    ]
}

/// What the worktree and its populated submodules say before any status.
#[derive(Default)]
struct Repositories {
    filters: BTreeSet<String>,
    hidden_files: BTreeSet<PathBuf>,
}

struct IndexEntry {
    path: PathBuf,
    is_hidden: bool,
    is_submodule: bool,
}

fn read_repositories(worktree: &Path, timeout: Timeout) -> Result<Repositories, CheckoutError> {
    let mut repositories = Repositories::default();
    let mut folders = vec![worktree.to_path_buf()];
    while let Some(folder) = folders.pop() {
        repositories
            .filters
            .extend(own_filters_of(&folder, timeout)?);
        for entry in index_entries_of(&folder, timeout)? {
            if entry.is_submodule && is_populated_submodule(&entry.path) {
                ensure_files_are_in(&entry.path, timeout)?;
                folders.push(entry.path.clone());
            }
            if entry.is_hidden && entry.path.symlink_metadata().is_ok() {
                repositories.hidden_files.insert(entry.path);
            }
        }
    }
    Ok(repositories)
}

fn own_filters_of(folder: &Path, timeout: Timeout) -> Result<Vec<String>, CheckoutError> {
    let arguments = [
        "config",
        "--show-scope",
        "--includes",
        "--name-only",
        "-z",
        "--get-regexp",
        FILTER_KEYS_PATTERN,
    ];
    let output = run_git_within(folder, arguments, timeout()?)?;
    if output.status.code() == Some(NO_MATCH_EXIT_CODE) {
        return Ok(Vec::new());
    }
    if !output.status.success() {
        return Err(git_failure("config", &output));
    }
    filters_of_repository_scopes(&output.stdout)
}

/// The filters of a `--show-scope -z` listing that the repository sets itself.
/// A name that is not UTF-8 cannot be given back to git as it is.
fn filters_of_repository_scopes(listing: &[u8]) -> Result<Vec<String>, CheckoutError> {
    let fields: Vec<&[u8]> = listing.split(|byte| *byte == 0).collect();
    fields
        .as_chunks::<2>()
        .0
        .iter()
        .filter(|[scope, _]| REPOSITORY_SCOPES.contains(scope))
        .map(|[_, key]| {
            let key = str::from_utf8(key).map_err(|_| CheckoutError::GitFailed {
                command: "config",
                reason: "the name of a filter is not UTF-8".to_owned(),
            })?;
            Ok(key
                .rsplit_once('.')
                .map_or(key, |(filter, _)| filter)
                .to_owned())
        })
        .collect()
}

fn index_entries_of(folder: &Path, timeout: Timeout) -> Result<Vec<IndexEntry>, CheckoutError> {
    let arguments = ["ls-files", "-v", "--stage", "-z"];
    let output = run_git_within(folder, arguments, timeout()?)?;
    if !output.status.success() {
        return Err(git_failure("ls-files", &output));
    }
    Ok(output
        .stdout
        .split(|byte| *byte == 0)
        .filter_map(|line| index_entry(folder, line))
        .collect())
}

/// One `<tag> <mode> <object> <stage>\t<path>` line: the tag is `S` for
/// `--skip-worktree` and lowercase for `--assume-unchanged`.
fn index_entry(folder: &Path, line: &[u8]) -> Option<IndexEntry> {
    let mut parts = line.splitn(2, |byte| *byte == b'\t');
    let (facts, path) = (parts.next()?, parts.next()?);
    let (tag, facts) = facts.split_first()?;
    Some(IndexEntry {
        path: folder.join(OsStr::from_bytes(path)),
        is_hidden: *tag == b'S' || tag.is_ascii_lowercase(),
        is_submodule: facts.trim_ascii_start().starts_with(SUBMODULE_MODE),
    })
}

fn is_populated_submodule(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|metadata| metadata.is_dir())
        && path.join(".git").symlink_metadata().is_ok()
}

/// Git looks for the files of a submodule where its own `core.worktree` says,
/// and the filters of the submodules below would be read in the wrong folder.
fn ensure_files_are_in(submodule: &Path, timeout: Timeout) -> Result<(), CheckoutError> {
    let output = run_git_within(submodule, ["rev-parse", "--show-toplevel"], timeout()?)?;
    if !output.status.success() {
        return Err(git_failure("rev-parse", &output));
    }
    let printed = output.stdout.strip_suffix(b"\n").unwrap_or(&output.stdout);
    let top_level = Path::new(OsStr::from_bytes(printed)).canonicalize();
    if matches!((top_level, submodule.canonicalize()), (Ok(top), Ok(own)) if top == own) {
        return Ok(());
    }
    Err(CheckoutError::GitFailed {
        command: "rev-parse",
        reason: format!("the files of {} are elsewhere", submodule.display()),
    })
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use pretty_assertions::assert_eq;

    use super::*;

    const TIMEOUT: Timeout = &|| Ok(Duration::from_secs(10));

    fn status_of(repository: &Path) -> String {
        let examination = examine_worktree(repository, TIMEOUT).unwrap();
        String::from_utf8_lossy(&examination.status).into_owned()
    }

    fn git(directory: &Path, arguments: &[&str]) {
        let status = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(arguments)
            .current_dir(directory)
            .output()
            .unwrap()
            .status;
        assert!(status.success(), "git {arguments:?}");
    }

    /// A committed repository whose file is filtered by `filter`, a filter its
    /// own configuration defines and that writes `marker` when it runs.
    fn repository_with_filter(directory: &Path, filter: &str, marker: &Path) {
        std::fs::create_dir_all(directory).unwrap();
        git(directory, &["init", "-q"]);
        std::fs::write(directory.join("file"), "content").unwrap();
        let attributes = format!("file filter={filter}\n");
        std::fs::write(directory.join(".gitattributes"), attributes).unwrap();
        git(directory, &["add", "."]);
        git(directory, &["commit", "-qm", "first"]);
        let command = format!("touch '{}'; cat", marker.display());
        git(
            directory,
            &["config", &format!("filter.{filter}.clean"), &command],
        );
        git(
            directory,
            &["config", &format!("filter.{filter}.required"), "true"],
        );
        std::fs::write(directory.join("file"), "changed").unwrap();
    }

    #[test]
    fn should_run_no_filter_of_the_repository_even_one_whose_name_holds_an_equals_sign() {
        let root = tempfile::tempdir().unwrap();
        let repository = root.path().join("repository");
        let marker = root.path().join("ran");
        repository_with_filter(&repository, "a=b", &marker);

        let status = status_of(&repository);

        assert_eq!(status, " M file\n");
        assert!(!marker.exists());
    }

    #[test]
    fn should_run_no_filter_of_a_submodule() {
        let root = tempfile::tempdir().unwrap();
        let repository = root.path().join("repository");
        let marker = root.path().join("ran");
        repository_with_filter(&repository.join("below"), "x", &marker);
        git(&repository, &["init", "-q"]);
        git(&repository, &["add", "below"]);
        git(&repository, &["commit", "-qm", "gitlink"]);

        let status = status_of(&repository);

        assert_eq!(status, " M below\n");
        assert!(!marker.exists());
    }

    #[test]
    fn should_show_untracked_files_the_configuration_hides() {
        let root = tempfile::tempdir().unwrap();
        git(root.path(), &["init", "-q"]);
        git(root.path(), &["config", "status.showUntrackedFiles", "no"]);
        std::fs::write(root.path().join("notes.txt"), "only copy").unwrap();

        let status = status_of(root.path());

        assert_eq!(status, "?? notes.txt\n");
    }

    #[test]
    fn should_keep_only_the_filters_the_repository_sets_itself() {
        let listing = b"global\0filter.lfs.clean\0local\0filter.a.b.process\0\
            worktree\0lfs.extension.x.clean\0command\0filter.y.clean\0";

        let filters = filters_of_repository_scopes(listing);

        assert_eq!(filters.unwrap(), ["filter.a.b", "lfs.extension.x"]);
    }

    #[test]
    fn should_count_the_files_git_is_told_not_to_look_at_while_they_are_there() {
        let root = tempfile::tempdir().unwrap();
        git(root.path(), &["init", "-q"]);
        for file in ["assumed", "skipped", "absent"] {
            std::fs::write(root.path().join(file), "committed").unwrap();
        }
        git(root.path(), &["add", "."]);
        git(root.path(), &["commit", "-qm", "first"]);
        git(
            root.path(),
            &["update-index", "--assume-unchanged", "assumed"],
        );
        git(
            root.path(),
            &["update-index", "--skip-worktree", "skipped", "absent"],
        );
        std::fs::write(root.path().join("assumed"), "local").unwrap();
        std::fs::write(root.path().join("skipped"), "local").unwrap();
        std::fs::remove_file(root.path().join("absent")).unwrap();

        let examination = examine_worktree(root.path(), TIMEOUT).unwrap();

        assert_eq!(examination.status, [] as [u8; 0]);
        assert_eq!(examination.hidden_file_count, 2);
    }

    #[test]
    fn should_fail_on_a_filter_whose_name_is_not_text() {
        let listing = b"local\0filter.x\xff.clean\0";

        let filters = filters_of_repository_scopes(listing);

        assert!(filters.is_err());
    }

    #[test]
    fn should_fail_on_a_submodule_whose_files_are_elsewhere() {
        let root = tempfile::tempdir().unwrap();
        let repository = root.path().join("repository");
        let marker = root.path().join("ran");
        let below = repository.join("below");
        repository_with_filter(&below, "x", &marker);
        git(&repository, &["init", "-q"]);
        git(&repository, &["add", "below"]);
        let elsewhere = repository.join("below ");
        std::fs::create_dir(&elsewhere).unwrap();
        git(
            &below,
            &["config", "core.worktree", elsewhere.to_str().unwrap()],
        );

        let examination = examine_worktree(&repository, TIMEOUT);

        assert!(examination.is_err());
        assert!(!marker.exists());
    }

    #[test]
    fn should_not_fetch_an_object_a_partial_clone_lacks() {
        let root = tempfile::tempdir().unwrap();
        let repository = root.path().join("repository");
        let marker = root.path().join("ran");
        std::fs::create_dir(&repository).unwrap();
        git(&repository, &["init", "-q"]);
        std::fs::write(repository.join("file"), "content").unwrap();
        git(&repository, &["add", "."]);
        git(&repository, &["commit", "-qm", "first"]);
        declare_partial_clone(&repository, &marker);
        remove_head_tree(&repository);
        std::fs::write(repository.join("file"), "changed").unwrap();
        git(&repository, &["add", "."]);

        let examination = examine_worktree(&repository, TIMEOUT);

        assert!(examination.is_err());
        assert!(!marker.exists());
    }

    /// Makes `repository` its own promisor remote, served by a command that
    /// writes `marker`.
    fn declare_partial_clone(repository: &Path, marker: &Path) {
        let command = format!("touch '{}'; false", marker.display());
        let url = repository.to_str().unwrap();
        for (key, value) in [
            ("core.repositoryformatversion", "1"),
            ("extensions.partialClone", "origin"),
            ("remote.origin.url", url),
            ("remote.origin.promisor", "true"),
            ("remote.origin.uploadpack", command.as_str()),
        ] {
            git(repository, &["config", key, value]);
        }
    }

    fn remove_head_tree(repository: &Path) {
        let output = Command::new("git")
            .args(["rev-parse", "HEAD^{tree}"])
            .current_dir(repository)
            .output()
            .unwrap();
        let tree = String::from_utf8(output.stdout).unwrap();
        let (folder, name) = tree.trim().split_at(2);
        let object = repository.join(".git/objects").join(folder).join(name);
        std::fs::remove_file(object).unwrap();
    }
}
