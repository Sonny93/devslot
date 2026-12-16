//! The fingerprint of what an app was started with (its command, its
//! environment, its ports), kept next to the registry. `ds up` compares it with
//! the current one to say that a running app needs `ds restart`. Only a hash is
//! stored: the `[env]` values may hold secrets.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::hex;

const DIRECTORY: &str = "app-fingerprints";
const FILE_MODE: u32 = 0o600;
const FINGERPRINT_BYTES: usize = 8;
const SEPARATOR: &[u8] = &[0];

/// The fingerprint of `run` started with `variables` (name and value pairs).
pub fn fingerprint_of<'a>(
    run: &str,
    variables: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(run.as_bytes());
    for (name, value) in variables {
        hasher.update(SEPARATOR);
        hasher.update(name.as_bytes());
        hasher.update(SEPARATOR);
        hasher.update(value.as_bytes());
    }
    let digest = hasher.finalize();
    hex(&digest[..FINGERPRINT_BYTES])
}

fn file_of(state_directory: &Path, instance: &str) -> PathBuf {
    state_directory.join(DIRECTORY).join(instance)
}

/// Keeps `fingerprint` as the one of the app of `instance`.
pub fn record_fingerprint(
    state_directory: &Path,
    instance: &str,
    fingerprint: &str,
) -> io::Result<()> {
    let file = file_of(state_directory, instance);
    if let Some(directory) = file.parent() {
        fs::create_dir_all(directory)?;
    }
    fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(FILE_MODE)
        .open(file)?
        .write_all(fingerprint.as_bytes())
}

/// The fingerprint kept for the app of `instance`, when there is one.
pub fn read_fingerprint(state_directory: &Path, instance: &str) -> Option<String> {
    let text = fs::read_to_string(file_of(state_directory, instance)).ok()?;
    Some(text.trim().to_owned())
}

/// Forgets the fingerprint of the app of `instance`.
pub fn forget_fingerprint(state_directory: &Path, instance: &str) {
    let _ = fs::remove_file(file_of(state_directory, instance));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_give_the_same_fingerprint_for_the_same_start() {
        let first = fingerprint_of("pnpm dev", [("PORT", "20050")]);
        let second = fingerprint_of("pnpm dev", [("PORT", "20050")]);

        assert_eq!(first, second);
    }

    #[test]
    fn should_change_the_fingerprint_when_a_value_changes() {
        let before = fingerprint_of("pnpm dev", [("PORT", "20050")]);
        let after = fingerprint_of("pnpm dev", [("PORT", "20051")]);

        assert_ne!(before, after);
    }

    #[test]
    fn should_not_confuse_a_name_and_a_value_that_move_a_character() {
        let before = fingerprint_of("x", [("AB", "C")]);
        let after = fingerprint_of("x", [("A", "BC")]);

        assert_ne!(before, after);
    }

    #[test]
    fn should_read_back_what_was_recorded_and_forget_it() {
        let directory = tempfile::tempdir().unwrap();

        record_fingerprint(directory.path(), "app-1", "abc").unwrap();
        let recorded = read_fingerprint(directory.path(), "app-1");
        forget_fingerprint(directory.path(), "app-1");

        assert_eq!(recorded.as_deref(), Some("abc"));
        assert_eq!(read_fingerprint(directory.path(), "app-1"), None);
    }
}
