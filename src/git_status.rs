//! `git status` on a repository nobody may have reviewed. Git runs the clean
//! filter a repository configures for itself while it compares files, so the
//! filters of its own configuration, and of its submodules, are emptied first.
//! The filters the user configured stay.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::checkout::{CheckoutError, git_failure, run_git_with_environment, run_git_within};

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

/// The output of `git status --porcelain` in `worktree`. It shows untracked
/// files and submodule changes whatever the configuration hides, and runs no
/// filter of the repository.
pub(crate) fn porcelain_status(
    worktree: &Path,
    timeout: Timeout,
) -> Result<Vec<u8>, CheckoutError> {
    let mut arguments: Vec<String> = repository_filters(worktree, timeout)?
        .iter()
        .flat_map(|filter| overrides_of(filter))
        .collect();
    arguments.extend(STATUS_ARGUMENTS.map(str::to_owned));
    let environment = [(EMPTY_VARIABLE, ""), (FALSE_VARIABLE, "false")];
    let output = run_git_with_environment(worktree, arguments, &environment, timeout()?)?;
    if !output.status.success() {
        return Err(git_failure("status", &output));
    }
    Ok(output.stdout)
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

fn repository_filters(
    worktree: &Path,
    timeout: Timeout,
) -> Result<BTreeSet<String>, CheckoutError> {
    let mut filters = BTreeSet::new();
    let mut folders = vec![worktree.to_path_buf()];
    while let Some(folder) = folders.pop() {
        filters.extend(own_filters_of(&folder, timeout)?);
        folders.extend(populated_submodules_of(&folder, timeout)?);
    }
    Ok(filters)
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
    Ok(filters_of_repository_scopes(&output.stdout))
}

/// The filters of a `--show-scope -z` listing that the repository sets itself.
fn filters_of_repository_scopes(listing: &[u8]) -> Vec<String> {
    let fields: Vec<&[u8]> = listing.split(|byte| *byte == 0).collect();
    fields
        .as_chunks::<2>()
        .0
        .iter()
        .filter(|[scope, _]| REPOSITORY_SCOPES.contains(scope))
        .filter_map(|[_, key]| {
            let key = String::from_utf8_lossy(key);
            key.rsplit_once('.').map(|(filter, _)| filter.to_owned())
        })
        .collect()
}

/// The submodules git status would walk into: the gitlinks of the index whose
/// folder holds a `.git`.
fn populated_submodules_of(folder: &Path, timeout: Timeout) -> Result<Vec<PathBuf>, CheckoutError> {
    let output = run_git_within(folder, ["ls-files", "--stage", "-z"], timeout()?)?;
    if !output.status.success() {
        return Err(git_failure("ls-files", &output));
    }
    Ok(output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|entry| entry.starts_with(SUBMODULE_MODE))
        .filter_map(|entry| entry.splitn(2, |byte| *byte == b'\t').nth(1))
        .map(|path| folder.join(OsStr::from_bytes(path)))
        .filter(|path| is_populated_submodule(path))
        .collect())
}

fn is_populated_submodule(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|metadata| metadata.is_dir())
        && path.join(".git").symlink_metadata().is_ok()
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use pretty_assertions::assert_eq;

    use super::*;

    const TIMEOUT: Timeout = &|| Ok(Duration::from_secs(10));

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

        let status = porcelain_status(&repository, TIMEOUT).unwrap();

        assert_eq!(String::from_utf8_lossy(&status), " M file\n");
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

        let status = porcelain_status(&repository, TIMEOUT).unwrap();

        assert_eq!(String::from_utf8_lossy(&status), " M below\n");
        assert!(!marker.exists());
    }

    #[test]
    fn should_show_untracked_files_the_configuration_hides() {
        let root = tempfile::tempdir().unwrap();
        git(root.path(), &["init", "-q"]);
        git(root.path(), &["config", "status.showUntrackedFiles", "no"]);
        std::fs::write(root.path().join("notes.txt"), "only copy").unwrap();

        let status = porcelain_status(root.path(), TIMEOUT).unwrap();

        assert_eq!(String::from_utf8_lossy(&status), "?? notes.txt\n");
    }

    #[test]
    fn should_keep_only_the_filters_the_repository_sets_itself() {
        let listing = b"global\0filter.lfs.clean\0local\0filter.a.b.process\0\
            worktree\0lfs.extension.x.clean\0command\0filter.y.clean\0";

        let filters = filters_of_repository_scopes(listing);

        assert_eq!(filters, ["filter.a.b", "lfs.extension.x"]);
    }
}
