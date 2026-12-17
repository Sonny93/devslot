//! What an action leaves under the state folder, so a server that stopped or
//! crashed while it ran loses nothing: `<instance>.running.json` while it
//! runs, `<instance>.result.json` once it ended. A file never holds more than
//! [`MAX_FILE_BYTES`].

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::routes::is_valid_name;

/// Where the files of the actions sit, under the state folder of devslot.
pub const ACTIONS_SUBPATH: &str = "ui/actions";
/// The most bytes read from one of these files.
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

const RUNNING_SUFFIX: &str = ".running.json";
const RESULT_SUFFIX: &str = ".result.json";
const DIRECTORY_MODE: u32 = 0o700;
const FILE_MODE: u32 = 0o600;
const MAX_LISTED: usize = 200;

/// The file of an action in progress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningFile {
    /// The action label.
    pub action: String,
    /// When it started, RFC 3339 UTC.
    pub since: String,
    /// The process that runs it.
    pub pid: u32,
}

/// The file of an action that ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultFile {
    /// The action label.
    pub action: String,
    /// The exit code of the command; `None` when it was killed.
    pub exit_code: Option<i32>,
    /// When it ended, RFC 3339 UTC.
    pub finished_at: String,
    /// What the command wrote on stdout, cut when long.
    pub stdout: String,
    /// What the command wrote on stderr, cut when long.
    pub stderr: String,
}

/// An action seen in the state folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionSummary {
    /// The instance it acts on.
    pub instance: String,
    /// The action label.
    pub action: String,
    /// Where it stands.
    pub status: ActionStatus,
}

/// Whether an action runs or ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionStatus {
    /// It runs; started at `since`.
    Running {
        /// RFC 3339 UTC.
        since: String,
    },
    /// It ended.
    Finished {
        /// The exit code of the command.
        exit_code: Option<i32>,
        /// RFC 3339 UTC.
        finished_at: String,
    },
}

/// The folder of the action files under `state_directory`.
pub fn actions_directory(state_directory: &Path) -> PathBuf {
    state_directory.join(ACTIONS_SUBPATH)
}

/// The file of the action in progress on `instance`.
pub fn running_path(directory: &Path, instance: &str) -> PathBuf {
    directory.join(format!("{instance}{RUNNING_SUFFIX}"))
}

/// The file of the last result on `instance`.
pub fn result_path(directory: &Path, instance: &str) -> PathBuf {
    directory.join(format!("{instance}{RESULT_SUFFIX}"))
}

/// Creates the folder, readable by its owner only.
pub fn create_directory(directory: &Path) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(DIRECTORY_MODE)
        .create(directory)
}

/// Writes `value` to `path` in one step: a reader sees the old file or the
/// new one, never half of it.
pub fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(FILE_MODE)
        .open(&temporary)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    fs::rename(&temporary, path)
}

/// The JSON file at `path`, read within [`MAX_FILE_BYTES`]; `None` when it is
/// missing, longer, or not what `T` describes.
pub fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

/// Removes `path`; a file that is not there is not a problem.
pub fn remove_if_present(path: &Path) {
    let _ = fs::remove_file(path);
}

/// The actions that run in the folder (their process still exists), by
/// instance name. Result files are not read.
pub fn running_summaries(directory: &Path) -> Vec<ActionSummary> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut found: Vec<ActionSummary> = entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .ends_with(RUNNING_SUFFIX)
        })
        .take(MAX_LISTED)
        .filter_map(|entry| summary_of(&entry.path()))
        .collect();
    found.sort_by(|left, right| left.instance.cmp(&right.instance));
    found
}

/// The actions in the folder: those that run (their process still exists),
/// then the last result of each instance with no action in progress, by
/// instance name.
pub fn summaries(directory: &Path) -> Vec<ActionSummary> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut found: Vec<ActionSummary> = entries
        .flatten()
        .take(MAX_LISTED * 2)
        .filter_map(|entry| summary_of(&entry.path()))
        .collect();
    found.sort_by(|left, right| left.instance.cmp(&right.instance));
    drop_results_of_running(found)
}

fn drop_results_of_running(found: Vec<ActionSummary>) -> Vec<ActionSummary> {
    let running: Vec<String> = found
        .iter()
        .filter(|summary| matches!(summary.status, ActionStatus::Running { .. }))
        .map(|summary| summary.instance.clone())
        .collect();
    found
        .into_iter()
        .filter(|summary| {
            matches!(summary.status, ActionStatus::Running { .. })
                || !running.contains(&summary.instance)
        })
        .take(MAX_LISTED)
        .collect()
}

fn summary_of(path: &Path) -> Option<ActionSummary> {
    let name = path.file_name()?.to_str()?;
    if let Some(instance) = name.strip_suffix(RUNNING_SUFFIX) {
        let file: RunningFile = read_json(path)?;
        return (is_valid_name(instance) && is_alive(file.pid)).then(|| ActionSummary {
            instance: instance.to_owned(),
            action: file.action,
            status: ActionStatus::Running { since: file.since },
        });
    }
    let instance = name.strip_suffix(RESULT_SUFFIX)?;
    let file: ResultFile = read_json(path)?;
    is_valid_name(instance).then(|| ActionSummary {
        instance: instance.to_owned(),
        action: file.action,
        status: ActionStatus::Finished {
            exit_code: file.exit_code,
            finished_at: file.finished_at,
        },
    })
}

fn is_alive(pid: u32) -> bool {
    Path::new("/proc").join(pid.to_string()).exists()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn running(pid: u32) -> RunningFile {
        RunningFile {
            action: "restart".to_owned(),
            since: "2026-12-17T10:00:00Z".to_owned(),
            pid,
        }
    }

    fn finished(code: i32) -> ResultFile {
        ResultFile {
            action: "start".to_owned(),
            exit_code: Some(code),
            finished_at: "2026-12-17T10:01:00Z".to_owned(),
            stdout: String::new(),
            stderr: String::new(),
        }
    }

    #[test]
    fn should_list_a_running_action_whose_process_exists() {
        let directory = tempfile::tempdir().unwrap();
        write_json(
            &running_path(directory.path(), "app-1"),
            &running(std::process::id()),
        )
        .unwrap();

        let listed = summaries(directory.path());

        assert_eq!(
            listed,
            vec![ActionSummary {
                instance: "app-1".to_owned(),
                action: "restart".to_owned(),
                status: ActionStatus::Running {
                    since: "2026-12-17T10:00:00Z".to_owned()
                },
            }]
        );
    }

    #[test]
    fn should_not_list_a_running_action_whose_process_is_gone() {
        let directory = tempfile::tempdir().unwrap();
        write_json(
            &running_path(directory.path(), "app-1"),
            &running(u32::MAX - 1),
        )
        .unwrap();

        assert_eq!(summaries(directory.path()), Vec::new());
    }

    #[test]
    fn should_list_the_last_result_of_an_instance_with_nothing_running() {
        let directory = tempfile::tempdir().unwrap();
        write_json(&result_path(directory.path(), "app-1"), &finished(0)).unwrap();
        write_json(&result_path(directory.path(), "app-2"), &finished(5)).unwrap();

        let listed = summaries(directory.path());

        assert_eq!(listed.len(), 2);
        assert_eq!(listed[1].instance, "app-2");
        assert_eq!(
            listed[1].status,
            ActionStatus::Finished {
                exit_code: Some(5),
                finished_at: "2026-12-17T10:01:00Z".to_owned()
            }
        );
    }

    #[test]
    fn should_hide_the_old_result_of_an_instance_whose_action_runs_again() {
        let directory = tempfile::tempdir().unwrap();
        write_json(&result_path(directory.path(), "app-1"), &finished(0)).unwrap();
        write_json(
            &running_path(directory.path(), "app-1"),
            &running(std::process::id()),
        )
        .unwrap();
        write_json(&result_path(directory.path(), "app-2"), &finished(0)).unwrap();

        let listed = summaries(directory.path());

        assert_eq!(listed.len(), 2);
        assert!(matches!(listed[0].status, ActionStatus::Running { .. }));
        assert_eq!(listed[1].instance, "app-2");
    }

    #[test]
    fn should_list_only_the_running_actions_when_asked_for_the_running_ones() {
        let directory = tempfile::tempdir().unwrap();
        write_json(&result_path(directory.path(), "app-1"), &finished(0)).unwrap();
        write_json(
            &running_path(directory.path(), "app-2"),
            &running(std::process::id()),
        )
        .unwrap();
        write_json(&running_path(directory.path(), "app-3"), &running(u32::MAX)).unwrap();

        let listed = running_summaries(directory.path());

        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].instance, "app-2");
        assert!(matches!(listed[0].status, ActionStatus::Running { .. }));
    }

    #[test]
    fn should_ignore_a_file_with_an_invalid_name_or_content() {
        let directory = tempfile::tempdir().unwrap();
        write_json(&result_path(directory.path(), "..x"), &finished(0)).unwrap();
        fs::write(result_path(directory.path(), "app-3"), "not json").unwrap();
        fs::write(directory.path().join("note.txt"), "x").unwrap();

        assert_eq!(summaries(directory.path()), Vec::new());
    }

    #[test]
    fn should_refuse_to_read_a_file_past_the_limit() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("big.json");
        let large = ResultFile {
            stdout: "x".repeat(usize::try_from(MAX_FILE_BYTES).unwrap()),
            ..finished(0)
        };
        write_json(&path, &large).unwrap();

        assert_eq!(read_json::<ResultFile>(&path), None);
    }
}
