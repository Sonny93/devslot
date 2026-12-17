//! What a running server writes about itself, so `ds ui start` can tell a
//! server of this build and these folders from another one.

use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::action_files::{create_directory, read_json, write_json};

const RECORD_SUBPATH: &str = "ui/server.json";
const OWN_PROGRAM: &str = "/proc/self/exe";
const BUILD_COMMIT: &str = match option_env!("DEVSLOT_BUILD_COMMIT") {
    Some(commit) => commit,
    None => "",
};

/// A server, as it describes itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerRecord {
    /// The process id of the server.
    pub pid: u32,
    /// The version of `ds` it runs.
    pub version: String,
    /// The commit `ds` was built from, empty when unknown.
    pub commit: String,
    /// The device and inode of the binary it runs.
    pub executable_id: (u64, u64),
    /// The config folder of devslot it reads.
    pub config_file: PathBuf,
    /// The state folder of devslot it uses.
    pub state_directory: PathBuf,
    /// The port it listens on.
    pub port: u16,
}

impl ServerRecord {
    /// The record of the running process.
    pub fn of_this_process(
        config_file: &Path,
        state_directory: &Path,
        port: u16,
    ) -> io::Result<Self> {
        let metadata = std::fs::metadata(OWN_PROGRAM)?;
        Ok(Self {
            pid: std::process::id(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            commit: BUILD_COMMIT.to_owned(),
            executable_id: (metadata.dev(), metadata.ino()),
            config_file: config_file.to_path_buf(),
            state_directory: state_directory.to_path_buf(),
            port,
        })
    }

    /// Whether `other` is the same build, run on the same folders and port.
    pub fn is_same_setup(&self, other: &Self) -> bool {
        self.version == other.version
            && self.commit == other.commit
            && self.executable_id == other.executable_id
            && self.config_file == other.config_file
            && self.state_directory == other.state_directory
            && self.port == other.port
    }
}

/// Where the record of the server of `state_directory` is kept.
pub fn record_path(state_directory: &Path) -> PathBuf {
    state_directory.join(RECORD_SUBPATH)
}

/// Writes `record`.
pub fn write_record(state_directory: &Path, record: &ServerRecord) -> io::Result<()> {
    let path = record_path(state_directory);
    if let Some(directory) = path.parent() {
        create_directory(directory)?;
    }
    write_json(&path, record)
}

/// The record of the server of `state_directory`, when there is a readable one.
pub fn read_record(state_directory: &Path) -> Option<ServerRecord> {
    read_json(&record_path(state_directory))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_read_back_what_was_written() {
        let directory = tempfile::tempdir().unwrap();
        let record =
            ServerRecord::of_this_process(Path::new("/c/config.toml"), directory.path(), 29999)
                .unwrap();

        write_record(directory.path(), &record).unwrap();

        assert_eq!(read_record(directory.path()), Some(record));
    }

    #[test]
    fn should_tell_another_port_or_folder_from_the_same_setup() {
        let directory = tempfile::tempdir().unwrap();
        let record =
            ServerRecord::of_this_process(Path::new("/c/config.toml"), directory.path(), 29999)
                .unwrap();
        let other_port = ServerRecord {
            port: 1,
            ..record.clone()
        };
        let other_folder = ServerRecord {
            config_file: PathBuf::from("/d/config.toml"),
            ..record.clone()
        };
        let other_build = ServerRecord {
            commit: "abc".to_owned(),
            ..record.clone()
        };

        assert!(record.is_same_setup(&record.clone()));
        assert!(!record.is_same_setup(&other_port));
        assert!(!record.is_same_setup(&other_folder));
        assert!(!record.is_same_setup(&other_build));
    }

    #[test]
    fn should_give_nothing_when_there_is_no_record() {
        let directory = tempfile::tempdir().unwrap();

        assert_eq!(read_record(directory.path()), None);
    }
}
