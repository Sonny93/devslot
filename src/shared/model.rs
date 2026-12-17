//! What the registry holds about shared servers: the servers of the machine
//! and what each instance uses of them.

use crate::project_config::is_valid_variable_name;
use crate::reserved_names::is_reserved;
use crate::service_images::family_of;

/// The longest name of a database or a role: the limit of a Postgres identifier.
pub const MAX_IDENTIFIER_LENGTH: usize = 63;
const MAX_SERVER_NAME_LENGTH: usize = 63;

/// The kind of server devslot knows how to share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedFamily {
    /// A Postgres server: one database and one role per instance.
    Postgres,
}

impl SharedFamily {
    /// The word the registry and the JSON output use.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Postgres => "postgres",
        }
    }

    /// The family written as `word`, when it is one.
    pub fn from_word(word: &str) -> Option<Self> {
        [Self::Postgres]
            .into_iter()
            .find(|family| family.word() == word)
    }

    /// The family of `image`, when devslot can share it.
    pub fn of_image(image: &str) -> Option<Self> {
        family_of(image).and_then(Self::from_word)
    }

    /// The container port the server listens on.
    pub const fn container_port(self) -> u16 {
        match self {
            Self::Postgres => 5432,
        }
    }
}

/// A shared server of the machine, as the registry remembers it. The registry
/// is the source of the servers; Docker only tells their state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedServerRecord {
    /// The container name, `<prefix>-<family>-<tag>`: opaque to every client.
    pub name: String,
    /// The exact image.
    pub image: String,
    /// What the server is.
    pub family: SharedFamily,
    /// The port published on 127.0.0.1, taken in slot 0.
    pub port: u16,
    /// The port of the container behind it.
    pub target: u16,
    /// The named volume that holds the data.
    pub volume: String,
}

/// The database and the role an instance owns on a shared server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedAssignment {
    /// The server.
    pub server: String,
    /// The port the server listens on, copied from the server so that the
    /// environment of the instance is built from the instance alone.
    pub port: u16,
    /// The database of the app.
    pub database: String,
    /// The role that owns it. Never printed.
    pub role: String,
    /// Whether the database and the role exist on the server: until then the
    /// instance keeps the service of its compose file.
    pub is_created: bool,
    /// The database of the tests, for a project that has one.
    pub test: Option<TestDatabase>,
}

impl SharedAssignment {
    /// The names of the databases the assignment holds.
    pub fn databases(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.database.as_str())
            .chain(self.test.iter().map(|test| test.name.as_str()))
    }

    /// The same assignment pointing at its test database, when it has one.
    pub fn of_test_database(&self) -> Option<Self> {
        self.test.as_ref().map(|test| Self {
            database: test.name.clone(),
            test: None,
            is_created: test.is_created,
            ..self.clone()
        })
    }

    /// The test database, when it was created.
    pub fn created_test_database(&self) -> Option<&str> {
        self.test
            .as_ref()
            .filter(|test| test.is_created)
            .map(|test| test.name.as_str())
    }
}

/// The second database of an instance whose project has one for its tests,
/// owned by the same role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestDatabase {
    /// Its name, ending in `_test`.
    pub name: String,
    /// Whether it was created on the server.
    pub is_created: bool,
}

/// What an instance uses, or could use, of a shared server: the compose
/// service it replaces, the variables the replacement is written through, and
/// the assignment once the registry gave one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedUse {
    /// The compose service that the shared server replaces.
    pub service: String,
    /// Its image.
    pub image: String,
    /// What the service is.
    pub family: SharedFamily,
    /// The variable that gives the published port.
    pub port_variable: String,
    /// The variable that gives `scale`: `0` once the server is shared.
    pub scale_variable: String,
    /// The variable that gives `POSTGRES_USER`.
    pub user_variable: String,
    /// The variable that gives `POSTGRES_PASSWORD`.
    pub password_variable: String,
    /// The variable that gives `POSTGRES_DB`.
    pub database_variable: String,
    /// Whether the last registration found the service shareable with sharing
    /// on. An inactive use that holds a database keeps counting as a user of
    /// its server until `ds rm`.
    pub is_active: bool,
    /// Whether the project runs its tests on another database than its
    /// development one, so the instance gets a second database.
    pub has_test_database: bool,
    /// The server, database and role, once assigned.
    pub assignment: Option<SharedAssignment>,
}

impl SharedUse {
    /// Whether the instance really runs on the shared server: the use is
    /// active and the database exists.
    pub fn is_switched(&self) -> bool {
        self.is_active
            && self
                .assignment
                .as_ref()
                .is_some_and(|assignment| assignment.is_created)
    }

    /// Whether every database the use needs exists.
    pub fn is_complete(&self) -> bool {
        self.is_switched() && (!self.has_test_database || self.test_database().is_some())
    }

    /// The test database, once the instance runs on it.
    pub fn test_database(&self) -> Option<&str> {
        self.assignment
            .as_ref()
            .filter(|_| self.is_switched() && self.has_test_database)
            .and_then(SharedAssignment::created_test_database)
    }

    /// The names of the five variables the switch writes.
    pub fn variables(&self) -> [&str; 5] {
        [
            &self.port_variable,
            &self.scale_variable,
            &self.user_variable,
            &self.password_variable,
            &self.database_variable,
        ]
        .map(String::as_str)
    }
}

/// Whether `name` is a name devslot gives a server: lowercase letters, digits
/// and dashes, starting with a letter or a digit, short enough for a container.
pub fn is_valid_server_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_SERVER_NAME_LENGTH
        && name.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
        && !name.starts_with('-')
}

/// Whether `name` can be a database or a role name devslot gives: lowercase
/// letters, digits and underscores, not starting with a digit.
pub fn is_valid_identifier(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_IDENTIFIER_LENGTH
        && name.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
        })
        && !name.starts_with(|character: char| character.is_ascii_digit())
}

/// Whether every variable name of `shared` is one devslot can export.
pub fn has_valid_variables(shared: &SharedUse) -> bool {
    shared
        .variables()
        .iter()
        .all(|name| is_valid_variable_name(name) && !is_reserved(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_recognise_the_postgres_family_from_an_image_with_a_registry_prefix() {
        assert_eq!(
            SharedFamily::of_image("docker.io/library/postgres:18"),
            Some(SharedFamily::Postgres)
        );
        assert_eq!(SharedFamily::of_image("postgis/postgis:18"), None);
    }

    #[test]
    fn should_refuse_a_server_name_that_could_break_a_command_line() {
        assert!(is_valid_server_name("devslot-postgres-18"));
        assert!(!is_valid_server_name("-flag"));
        assert!(!is_valid_server_name("Upper"));
        assert!(!is_valid_server_name("a b"));
    }

    #[test]
    fn should_refuse_an_identifier_that_is_not_lowercase_letters_digits_and_underscores() {
        assert!(is_valid_identifier("my_links_3f2a"));
        assert!(!is_valid_identifier("my-links"));
        assert!(!is_valid_identifier("1abc"));
        assert!(!is_valid_identifier(&"a".repeat(64)));
    }
}
