//! Reading what git leaves on disk without trusting it: no link is followed,
//! a FIFO cannot block and no more than a bound is read.

use std::fs::{self, OpenOptions};
use std::io::Read as _;
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::path::Path;

/// The text of `path` when it is a regular file, not a link, of at most
/// `max_bytes`.
pub(crate) fn read_small_file(path: &Path, max_bytes: u64) -> Option<String> {
    if !is_regular_file(path) {
        return None;
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(open_flags())
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(max_bytes + 1).read_to_end(&mut bytes).ok()?;
    if u64::try_from(bytes.len()).is_ok_and(|length| length > max_bytes) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

pub(super) fn is_regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
}

/// Whether `path` is a folder itself, not a link to one.
pub(super) fn is_real_directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir())
}

/// Whether both paths name the same entry of the same disk.
pub(super) fn is_same_entry(first: &Path, second: &Path) -> bool {
    let identity = |path: &Path| {
        fs::symlink_metadata(path)
            .ok()
            .map(|metadata| (metadata.dev(), metadata.ino()))
    };
    identity(first).is_some_and(|found| identity(second) == Some(found))
}

fn open_flags() -> i32 {
    let flags = rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK;
    i32::try_from(flags.bits()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::process::Command;

    use super::*;

    const BOUND: u64 = 16;

    #[test]
    fn should_read_a_small_regular_file() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("f"), "gitdir: x").unwrap();

        assert_eq!(
            read_small_file(&folder.path().join("f"), BOUND),
            Some("gitdir: x".to_owned())
        );
    }

    #[test]
    fn should_read_nothing_from_a_link_a_fifo_or_a_large_file() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("small"), "x").unwrap();
        symlink("small", folder.path().join("link")).unwrap();
        Command::new("mkfifo")
            .arg(folder.path().join("fifo"))
            .status()
            .unwrap();
        fs::write(folder.path().join("large"), "a".repeat(17)).unwrap();

        for name in ["link", "fifo", "large"] {
            assert_eq!(read_small_file(&folder.path().join(name), BOUND), None);
        }
    }
}
