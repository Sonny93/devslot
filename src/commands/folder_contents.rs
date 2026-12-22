//! What a folder git does not know holds, read without following any link: the
//! files it would lose, and what forbids deleting it.

use std::fs::Metadata;
use std::io::{self, ErrorKind};
use std::os::unix::ffi::OsStringExt as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

const MOUNT_TABLE: &str = "/proc/self/mountinfo";
const MOUNT_POINT_FIELD: usize = 4;
const GIT_ENTRY: &str = ".git";
const SHOWN_NAMES: usize = 5;
const OCTAL: u32 = 8;
const OCTAL_DIGITS: usize = 3;

/// Why a folder is not deleted, whatever is confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Obstacle {
    /// A `.git` below it: a repository or a worktree lives there.
    NestedRepository(PathBuf),
    /// Another disk or folder is mounted there: deleting would reach into it.
    MountPoint(PathBuf),
    /// An entry of another user, such as a file a container wrote as root.
    ForeignOwner(PathBuf),
    /// An entry that cannot be read: what it holds is unknown.
    Unreadable(PathBuf),
}

/// What a folder holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contents {
    /// The folder and the folders below it, each before its children.
    pub directories: Vec<PathBuf>,
    /// Everything that is not a folder, links included.
    pub files: usize,
    /// The size of those files.
    pub bytes: u64,
    /// The first of them, relative to the folder.
    pub first_names: Vec<String>,
    /// Changes when an entry is added, removed or written.
    pub digest: [u8; 32],
}

/// The mount points of the machine.
pub fn mount_points() -> io::Result<Vec<PathBuf>> {
    let table = std::fs::read(MOUNT_TABLE)?;
    Ok(table
        .split(|byte| *byte == b'\n')
        .filter_map(|line| {
            line.split(|byte| *byte == b' ')
                .nth(MOUNT_POINT_FIELD)
                .map(unescaped_path)
        })
        .collect())
}

/// The path of a mount table field, where a space, a tab, a line break and a
/// backslash are written as three octal digits after a backslash.
fn unescaped_path(field: &[u8]) -> PathBuf {
    let mut bytes = Vec::with_capacity(field.len());
    let mut rest = field;
    while let Some((&first, after)) = rest.split_first() {
        let escaped = (first == b'\\')
            .then(|| after.get(..OCTAL_DIGITS))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, OCTAL).ok());
        if let Some(byte) = escaped {
            bytes.push(byte);
            rest = &after[OCTAL_DIGITS..];
        } else {
            bytes.push(first);
            rest = after;
        }
    }
    PathBuf::from(std::ffi::OsString::from_vec(bytes))
}

/// Reads everything below `folder` (canonical), which `owner` must own.
pub fn read_contents(
    folder: &Path,
    owner: u32,
    mount_points: &[PathBuf],
) -> Result<Contents, Obstacle> {
    if let Some(mount) = mount_points.iter().find(|mount| mount.starts_with(folder)) {
        return Err(Obstacle::MountPoint(mount.clone()));
    }
    let mut reading = Reading::new(folder, owner);
    let mut pending = vec![folder.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for (path, metadata) in reading.entries_of(&directory)? {
            if metadata.is_dir() {
                pending.push(path);
            }
        }
        reading.contents.directories.push(directory);
    }
    Ok(reading.finish())
}

struct Reading<'a> {
    folder: &'a Path,
    owner: u32,
    hasher: Sha256,
    contents: Contents,
}

impl<'a> Reading<'a> {
    fn new(folder: &'a Path, owner: u32) -> Self {
        Self {
            folder,
            owner,
            hasher: Sha256::new(),
            contents: Contents {
                directories: Vec::new(),
                files: 0,
                bytes: 0,
                first_names: Vec::new(),
                digest: [0; 32],
            },
        }
    }

    /// The entries of `directory`, by name, each checked and counted.
    fn entries_of(&mut self, directory: &Path) -> Result<Vec<(PathBuf, Metadata)>, Obstacle> {
        let unreadable = |_: io::Error| Obstacle::Unreadable(directory.to_path_buf());
        if is_bare_repository(directory) {
            return Err(Obstacle::NestedRepository(directory.to_path_buf()));
        }
        self.ensure_owned(directory, &metadata_of(directory)?)?;
        let mut paths = std::fs::read_dir(directory)
            .map_err(unreadable)?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<io::Result<Vec<_>>>()
            .map_err(unreadable)?;
        paths.sort();
        paths
            .into_iter()
            .map(|path| {
                let metadata = metadata_of(&path)?;
                self.add(directory, &path, &metadata)?;
                Ok((path, metadata))
            })
            .collect()
    }

    fn add(&mut self, directory: &Path, path: &Path, metadata: &Metadata) -> Result<(), Obstacle> {
        let is_own_git_file = directory == self.folder && metadata.is_file();
        if path.file_name().is_some_and(|name| name == GIT_ENTRY) && !is_own_git_file {
            return Err(Obstacle::NestedRepository(directory.to_path_buf()));
        }
        self.ensure_owned(path, metadata)?;
        let relative = path.strip_prefix(self.folder).unwrap_or(path);
        self.hasher.update(relative.as_os_str().as_encoded_bytes());
        for number in [u64::from(metadata.mode()), metadata.ino(), metadata.len()] {
            self.hasher.update(number.to_le_bytes());
        }
        if metadata.is_dir() {
            return Ok(());
        }
        self.hasher.update(metadata.mtime().to_le_bytes());
        self.hasher.update(metadata.mtime_nsec().to_le_bytes());
        self.contents.files += 1;
        self.contents.bytes += metadata.len();
        if self.contents.first_names.len() < SHOWN_NAMES {
            self.contents
                .first_names
                .push(relative.display().to_string());
        }
        Ok(())
    }

    fn ensure_owned(&self, path: &Path, metadata: &Metadata) -> Result<(), Obstacle> {
        if metadata.uid() == self.owner {
            return Ok(());
        }
        Err(Obstacle::ForeignOwner(path.to_path_buf()))
    }

    fn finish(mut self) -> Contents {
        self.contents.digest = self.hasher.finalize().into();
        self.contents
    }
}

/// A repository without a `.git`, told from the entries git needs.
fn is_bare_repository(directory: &Path) -> bool {
    directory.join("HEAD").symlink_metadata().is_ok()
        && directory.join("objects").is_dir()
        && directory.join("refs").is_dir()
}

fn metadata_of(path: &Path) -> Result<Metadata, Obstacle> {
    std::fs::symlink_metadata(path).map_err(|_| Obstacle::Unreadable(path.to_path_buf()))
}

/// Removes the folders of `contents`, which held no file, deepest first. A file
/// written since makes `rmdir` fail, and stays.
pub fn remove_empty_folders(contents: &Contents) -> io::Result<()> {
    for directory in contents.directories.iter().rev() {
        match std::fs::remove_dir(directory) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn read(folder: &Path) -> Result<Contents, Obstacle> {
        read_contents(folder, rustix::process::getuid().as_raw(), &[])
    }

    fn folder_with(entries: &[&str]) -> (tempfile::TempDir, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().canonicalize().unwrap().join("left");
        std::fs::create_dir(&folder).unwrap();
        for entry in entries {
            let path = folder.join(entry);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "abc").unwrap();
        }
        (root, folder)
    }

    #[test]
    fn should_refuse_a_bare_repository_below_the_folder() {
        let (_root, folder) = folder_with(&[
            "a/backup.git/HEAD",
            "a/backup.git/objects/pack",
            "a/backup.git/refs/heads/main",
        ]);

        let obstacle = read(&folder).unwrap_err();

        assert_eq!(
            obstacle,
            Obstacle::NestedRepository(folder.join("a/backup.git"))
        );
    }

    #[test]
    fn should_count_files_and_links_without_following_them() {
        let (root, folder) = folder_with(&["notes/a.txt"]);
        std::fs::write(root.path().join("outside"), "a long file outside").unwrap();
        std::os::unix::fs::symlink(root.path(), folder.join("link")).unwrap();

        let contents = read(&folder).unwrap();

        assert_eq!(contents.files, 2);
        assert_eq!(
            contents.directories,
            vec![folder.clone(), folder.join("notes")]
        );
        assert_eq!(contents.first_names, vec!["link", "notes/a.txt"]);
    }

    #[test]
    fn should_change_the_digest_when_a_file_is_written() {
        let (_root, folder) = folder_with(&["a.txt"]);
        let before = read(&folder).unwrap().digest;

        std::fs::write(folder.join("a.txt"), "abcdef").unwrap();

        assert_ne!(read(&folder).unwrap().digest, before);
    }

    #[test]
    fn should_refuse_a_repository_below_the_folder_but_not_its_own_git_file() {
        let (_root, forgotten) = folder_with(&[".git"]);
        let (_other_root, nested) = folder_with(&["deep/repo/.git"]);

        assert_eq!(read(&forgotten).unwrap().files, 1);
        assert_eq!(
            read(&nested),
            Err(Obstacle::NestedRepository(nested.join("deep/repo")))
        );
    }

    #[test]
    fn should_refuse_a_mount_point_below_the_folder_and_an_entry_of_another_user() {
        let (_root, folder) = folder_with(&["data/a"]);
        let mounts = [folder.join("data")];

        assert_eq!(
            read_contents(&folder, rustix::process::getuid().as_raw(), &mounts),
            Err(Obstacle::MountPoint(folder.join("data")))
        );
        assert_eq!(
            read_contents(&folder, u32::MAX - 1, &[]),
            Err(Obstacle::ForeignOwner(folder.clone()))
        );
    }

    #[test]
    fn should_keep_a_file_written_after_the_folder_was_read() {
        let (_root, folder) = folder_with(&[]);
        std::fs::create_dir(folder.join("empty")).unwrap();
        let contents = read(&folder).unwrap();
        std::fs::write(folder.join("late"), "work").unwrap();

        let removal = remove_empty_folders(&contents);

        assert!(removal.is_err());
        assert!(folder.join("late").exists());
    }

    #[test]
    fn should_read_an_escaped_mount_point() {
        assert_eq!(
            unescaped_path(br"/mnt/my\040disk\134x"),
            PathBuf::from(r"/mnt/my disk\x")
        );
    }
}
