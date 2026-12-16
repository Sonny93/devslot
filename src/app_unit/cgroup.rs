//! Telling the processes of a unit by their cgroup, and killing a unit's cgroup
//! when no systemd user manager can be asked.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::SLICE;

/// The cgroup tree of this machine.
pub const SYSTEM_CGROUP_ROOT: &str = "/sys/fs/cgroup";

const KILL_FILE: &str = "cgroup.kill";
const KILL_VALUE: &str = "1";
const CGROUP_PATH_COLUMN: usize = 2;

/// The folder of the cgroup of `unit` for the user `uid`, below `root`.
fn unit_directory(root: &Path, uid: u32, unit: &str) -> PathBuf {
    root.join("user.slice")
        .join(format!("user-{uid}.slice"))
        .join(format!("user@{uid}.service"))
        .join(SLICE)
        .join(unit)
}

/// Kills every process of the cgroup of `unit`, with the kernel's
/// `cgroup.kill`. Nothing to kill (no such cgroup) is a success; a cgroup
/// that cannot be killed gives its folder and the error.
pub fn kill_unit_by_cgroup(root: &Path, uid: u32, unit: &str) -> Result<(), (PathBuf, io::Error)> {
    let directory = unit_directory(root, uid, unit);
    match fs::write(directory.join(KILL_FILE), KILL_VALUE) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err((directory, error)),
    }
}

/// Whether a process whose `/proc/<pid>/cgroup` reads `cgroup_text` runs in
/// the cgroup of `unit`, or in one below it.
pub fn belongs_to_unit(cgroup_text: &str, unit: &str) -> bool {
    cgroup_text.lines().any(|line| {
        let Some(path) = line.splitn(3, ':').nth(CGROUP_PATH_COLUMN) else {
            return false;
        };
        let mut components = path.split('/').skip_while(|component| *component != SLICE);
        components.next();
        components.next() == Some(unit)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNIT: &str = "devslot-app-app-1.service";

    #[test]
    fn should_recognize_the_main_process_of_the_unit() {
        let text =
            format!("0::/user.slice/user-1000.slice/user@1000.service/devslot.slice/{UNIT}\n");

        assert!(belongs_to_unit(&text, UNIT));
    }

    #[test]
    fn should_recognize_a_process_in_a_cgroup_below_the_unit() {
        let text = format!("0::/user.slice/user@1000.service/devslot.slice/{UNIT}/inner\n");

        assert!(belongs_to_unit(&text, UNIT));
    }

    #[test]
    fn should_not_recognize_the_unit_of_another_instance() {
        let text = "0::/user.slice/user@1000.service/devslot.slice/devslot-app-app-2.service\n";

        assert!(!belongs_to_unit(text, UNIT));
    }

    #[test]
    fn should_not_recognize_a_process_that_only_carries_the_name_of_the_unit() {
        let text = format!("0::/user.slice/user@1000.service/app.slice/{UNIT}\n");

        assert!(!belongs_to_unit(&text, UNIT));
    }

    #[test]
    fn should_not_kill_anything_when_the_cgroup_does_not_exist() {
        let root = tempfile::tempdir().unwrap();

        assert!(kill_unit_by_cgroup(root.path(), 1000, UNIT).is_ok());
    }

    #[test]
    fn should_write_the_kill_file_of_the_cgroup_of_the_unit() {
        let root = tempfile::tempdir().unwrap();
        let directory = unit_directory(root.path(), 1000, UNIT);
        fs::create_dir_all(&directory).unwrap();

        kill_unit_by_cgroup(root.path(), 1000, UNIT).unwrap();

        assert_eq!(fs::read_to_string(directory.join(KILL_FILE)).unwrap(), "1");
    }
}
