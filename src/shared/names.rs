//! The names devslot gives to shared servers, databases and roles.

use sha2::{Digest, Sha256};
use std::fmt::Write as _;

use super::model::{MAX_IDENTIFIER_LENGTH, SharedFamily, is_valid_identifier};

const SERVER_PREFIX: &str = "devslot";
const ROLE_PREFIX: &str = "ds_";
const DIGIT_PREFIX: &str = "i_";
const HASH_LENGTH: usize = 6;
const IDENTITY_LENGTH: usize = 12;
const TEST_SUFFIX: &str = "_test";

/// The first characters of the hash of `text`, in hex.
pub fn short_hash(text: &str, length: usize) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
        .chars()
        .take(length)
        .collect()
}

/// Who owns the shared servers and databases this registry made: the hash of
/// the path of its file, so two registries never take over each other's.
pub fn registry_identity(registry_file: &std::path::Path) -> String {
    short_hash(&registry_file.display().to_string(), IDENTITY_LENGTH)
}

/// The tag of `image`, `None` when there is none or it is `latest`.
pub fn exact_tag(image: &str) -> Option<&str> {
    let last = image.rsplit('/').next()?;
    let (_, tag) = last.split_once(':')?;
    let tag = tag.split('@').next()?;
    (!tag.is_empty() && tag != "latest").then_some(tag)
}

/// `devslot-<family>-<tag>`, with the characters of the tag outside letters
/// and digits turned into dashes: `postgres:18.7` gives `devslot-postgres-18-7`.
pub fn server_name(family: SharedFamily, image: &str) -> Option<String> {
    let tag = exact_tag(image)?;
    let clean: String = tag
        .to_ascii_lowercase()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect();
    Some(format!("{SERVER_PREFIX}-{}-{clean}", family.word()))
}

/// The same name with a hash of the image added, for the day two images give
/// the same name.
pub fn server_name_with_hash(base: &str, image: &str) -> String {
    format!("{base}-{}", short_hash(image, 4))
}

/// The volume of a server.
pub fn volume_name(server: &str) -> String {
    format!("{server}-data")
}

/// A Postgres identifier made from an instance name: lowercase letters, digits
/// and underscores, not starting with a digit, at most 63 characters.
pub fn identifier_of(text: &str, prefix: &str) -> String {
    let cleaned: String = text
        .to_ascii_lowercase()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '_'
            }
        })
        .collect();
    let mut identifier = format!("{prefix}{cleaned}");
    if identifier.starts_with(|character: char| character.is_ascii_digit()) {
        identifier.insert_str(0, DIGIT_PREFIX);
    }
    identifier.truncate(MAX_IDENTIFIER_LENGTH);
    identifier
}

/// The database name for an instance: its name, with underscores.
pub fn database_name(instance_name: &str) -> String {
    identifier_of(instance_name, "")
}

/// The role name for an instance. It always differs from the database name, so
/// that a role name never shows up where a database name is printed.
pub fn role_name(instance_name: &str) -> String {
    identifier_of(instance_name, ROLE_PREFIX)
}

/// `identifier` with a hash of `path` added, cut to fit.
pub fn with_hash(identifier: &str, path: &str) -> String {
    hashed_within(identifier, path, MAX_IDENTIFIER_LENGTH)
}

/// The name of the test database that goes with `database`: the suffix is
/// kept when the name has to be cut.
pub fn test_database_name(database: &str) -> String {
    let head: String = database
        .chars()
        .take(MAX_IDENTIFIER_LENGTH - TEST_SUFFIX.len())
        .collect();
    format!("{head}{TEST_SUFFIX}")
}

/// [`test_database_name`] with a hash of `path` before the suffix, for a name
/// that is already taken.
pub fn hashed_test_database_name(database: &str, path: &str) -> String {
    let head = hashed_within(database, path, MAX_IDENTIFIER_LENGTH - TEST_SUFFIX.len());
    format!("{head}{TEST_SUFFIX}")
}

fn hashed_within(identifier: &str, path: &str, length: usize) -> String {
    let hash = short_hash(path, HASH_LENGTH);
    let keep = length - HASH_LENGTH - 1;
    let head: String = identifier.chars().take(keep).collect();
    format!("{head}_{hash}")
}

/// Whether `candidate` is a name devslot may use as given.
pub fn is_usable(candidate: &str) -> bool {
    is_valid_identifier(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_name_the_server_after_the_family_and_the_tag() {
        assert_eq!(
            server_name(SharedFamily::Postgres, "postgres:18"),
            Some("devslot-postgres-18".to_owned())
        );
        assert_eq!(
            server_name(
                SharedFamily::Postgres,
                "docker.io/library/postgres:18.7-alpine"
            ),
            Some("devslot-postgres-18-7-alpine".to_owned())
        );
    }

    #[test]
    fn should_give_no_server_when_the_image_has_no_exact_tag() {
        assert_eq!(server_name(SharedFamily::Postgres, "postgres"), None);
        assert_eq!(server_name(SharedFamily::Postgres, "postgres:latest"), None);
    }

    #[test]
    fn should_keep_the_database_and_the_role_different() {
        let database = database_name("kiloz-489e");
        let role = role_name("kiloz-489e");

        assert_eq!(database, "kiloz_489e");
        assert_ne!(database, role);
        assert!(is_usable(&role));
    }

    #[test]
    fn should_keep_the_test_suffix_when_the_name_is_cut() {
        let long = "a".repeat(63);

        let plain = test_database_name(&long);
        let hashed = hashed_test_database_name(&long, "/work/app");

        for name in [plain, hashed] {
            assert_eq!(name.len(), MAX_IDENTIFIER_LENGTH);
            assert!(name.ends_with("_test"));
        }
    }

    #[test]
    fn should_not_start_an_identifier_with_a_digit_or_exceed_the_limit() {
        assert!(database_name("1-app").starts_with("i_1_app"));
        assert!(database_name(&"a".repeat(100)).len() <= MAX_IDENTIFIER_LENGTH);
        assert!(with_hash(&"a".repeat(63), "/work/app").len() <= MAX_IDENTIFIER_LENGTH);
    }
}
