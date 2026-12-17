//! The passwords of the shared servers and roles: one file per secret in a
//! folder only the user can read, created once and never printed.

use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use super::error::SharedError;

const FOLDER_MODE: u32 = 0o700;
const FILE_MODE: u32 = 0o600;
const SECRET_BYTES: usize = 24;
const RANDOM_SOURCE: &str = "/dev/urandom";
const SERVER_SUFFIX: &str = ".server";
const ROLE_SUFFIX: &str = ".role";
const SUPERUSER_PREFIX: &str = "dsadmin_";
const SUPERUSER_SUFFIX_BYTES: usize = 4;

/// The login of the superuser of a server.
#[derive(Clone, PartialEq, Eq)]
pub struct Login {
    /// The role name.
    pub user: String,
    /// Its password.
    pub password: String,
}

impl std::fmt::Debug for Login {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Login")
            .field("user", &self.user)
            .field("password", &"<hidden>")
            .finish()
    }
}

/// The folder of secrets.
#[derive(Debug, Clone)]
pub struct SecretStore {
    directory: PathBuf,
}

impl SecretStore {
    /// The store in `<state>/shared-secrets`.
    pub fn in_state(state_directory: &Path) -> Self {
        Self {
            directory: state_directory.join("shared-secrets"),
        }
    }

    fn error(&self, reason: &impl ToString) -> SharedError {
        SharedError::Secrets {
            path: self.directory.display().to_string(),
            reason: reason.to_string(),
        }
    }

    fn ensure_directory(&self) -> Result<(), SharedError> {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(FOLDER_MODE);
        builder
            .create(&self.directory)
            .map_err(|error| self.error(&error))
    }

    fn read(&self, file_name: &str) -> Result<Option<String>, SharedError> {
        let mut text = String::new();
        match File::open(self.directory.join(file_name)) {
            Ok(mut file) => file
                .read_to_string(&mut text)
                .map_err(|error| self.error(&error))?,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(self.error(&error)),
        };
        Ok(Some(text))
    }

    fn create(&self, file_name: &str, content: &str) -> Result<(), SharedError> {
        self.ensure_directory()?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(FILE_MODE)
            .open(self.directory.join(file_name))
            .map_err(|error| self.error(&error))?;
        file.write_all(content.as_bytes())
            .map_err(|error| self.error(&error))
    }

    fn remove(&self, file_name: &str) -> Result<(), SharedError> {
        match fs::remove_file(self.directory.join(file_name)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(self.error(&error)),
            _ => Ok(()),
        }
    }

    fn random_hex(&self, bytes: usize) -> Result<String, SharedError> {
        let mut buffer = vec![0_u8; bytes];
        File::open(RANDOM_SOURCE)
            .and_then(|mut source| source.read_exact(&mut buffer))
            .map_err(|error| self.error(&error))?;
        Ok(buffer.iter().fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        }))
    }

    /// The superuser login of `server`, when it was made.
    pub fn superuser(&self, server: &str) -> Result<Option<Login>, SharedError> {
        let Some(text) = self.read(&format!("{server}{SERVER_SUFFIX}"))? else {
            return Ok(None);
        };
        let mut lines = text.lines();
        Ok(match (lines.next(), lines.next()) {
            (Some(user), Some(password)) if !user.is_empty() && !password.is_empty() => {
                Some(Login {
                    user: user.to_owned(),
                    password: password.to_owned(),
                })
            }
            _ => None,
        })
    }

    /// The superuser login of `server`, generated once.
    pub fn ensure_superuser(&self, server: &str) -> Result<Login, SharedError> {
        if let Some(login) = self.superuser(server)? {
            return Ok(login);
        }
        let login = Login {
            user: format!(
                "{SUPERUSER_PREFIX}{}",
                self.random_hex(SUPERUSER_SUFFIX_BYTES)?
            ),
            password: self.random_hex(SECRET_BYTES)?,
        };
        self.remove(&format!("{server}{SERVER_SUFFIX}"))?;
        self.create(
            &format!("{server}{SERVER_SUFFIX}"),
            &format!("{}\n{}\n", login.user, login.password),
        )?;
        Ok(login)
    }

    /// Forgets the superuser of `server`.
    pub fn forget_superuser(&self, server: &str) -> Result<(), SharedError> {
        self.remove(&format!("{server}{SERVER_SUFFIX}"))
    }

    /// The password of `role`, when it was made.
    pub fn role_password(&self, role: &str) -> Result<Option<String>, SharedError> {
        Ok(self
            .read(&format!("{role}{ROLE_SUFFIX}"))?
            .map(|text| text.trim().to_owned())
            .filter(|password| !password.is_empty()))
    }

    /// The password of `role`, generated once.
    pub fn ensure_role_password(&self, role: &str) -> Result<String, SharedError> {
        if let Some(password) = self.role_password(role)? {
            return Ok(password);
        }
        let password = self.random_hex(SECRET_BYTES)?;
        self.remove(&format!("{role}{ROLE_SUFFIX}"))?;
        self.create(&format!("{role}{ROLE_SUFFIX}"), &format!("{password}\n"))?;
        Ok(password)
    }

    /// Forgets the password of `role`.
    pub fn forget_role_password(&self, role: &str) -> Result<(), SharedError> {
        self.remove(&format!("{role}{ROLE_SUFFIX}"))
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn store() -> (tempfile::TempDir, SecretStore) {
        let directory = tempfile::tempdir().unwrap();
        let store = SecretStore::in_state(directory.path());
        (directory, store)
    }

    #[test]
    fn should_keep_the_same_role_password_when_asked_twice() {
        let (_directory, store) = store();

        let first = store.ensure_role_password("ds_app").unwrap();
        let second = store.ensure_role_password("ds_app").unwrap();

        assert_eq!(first, second);
        assert_eq!(first.len(), SECRET_BYTES * 2);
    }

    #[test]
    fn should_make_the_secret_files_readable_by_the_user_only() {
        let (directory, store) = store();
        store.ensure_role_password("ds_app").unwrap();
        store.ensure_superuser("devslot-postgres-18").unwrap();

        let folder = directory.path().join("shared-secrets");
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;

        assert_eq!(mode(&folder), FOLDER_MODE);
        assert_eq!(mode(&folder.join("ds_app.role")), FILE_MODE);
        assert_eq!(mode(&folder.join("devslot-postgres-18.server")), FILE_MODE);
    }

    #[test]
    fn should_forget_only_the_password_of_the_given_role() {
        let (_directory, store) = store();
        store.ensure_role_password("ds_app").unwrap();
        store.ensure_role_password("ds_other").unwrap();

        store.forget_role_password("ds_app").unwrap();

        assert_eq!(store.role_password("ds_app").unwrap(), None);
        assert!(store.role_password("ds_other").unwrap().is_some());
    }

    #[test]
    fn should_not_show_the_password_when_a_login_is_debug_printed() {
        let login = Login {
            user: "dsadmin_1".to_owned(),
            password: "topsecret".to_owned(),
        };

        assert!(!format!("{login:?}").contains("topsecret"));
    }
}
