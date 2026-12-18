//! The variables an instance gets once it runs on a shared server.

use crate::paths::DevslotPaths;
use crate::project_config::EnvSetting;
use crate::registry::record::InstanceRecord;

use super::model::{Access, ServiceVariables, SharedUse};
use super::secrets::SecretStore;

/// The source of the variables that are safe to print.
pub const SHARED_FILE: &str = "shared server";
/// The source of the credentials, which `ds env` and `ds info` never print.
pub const SHARED_SECRET_FILE: &str = "shared server credentials";
/// The source of the database name, which only goes into the `.env` blocks: a
/// value of the process environment would win over `.env.test` and point the
/// tests at the development database.
pub const SHARED_BLOCK_FILE: &str = "shared server, .env only";
/// The value of the scale variable: the compose service stays off.
pub const SCALE_OFF: &str = "0";

/// The settings a switched use adds: the server port and the scale variable,
/// then the user, the password and the database of a Postgres server, or the
/// web port of a mailpit one. A database use whose password is missing adds
/// nothing, so the app never runs half switched.
pub fn settings_of_use(shared: &SharedUse, secrets: &SecretStore) -> Vec<EnvSetting> {
    let Some(assignment) = shared.assignment.as_ref().filter(|_| shared.is_switched()) else {
        return Vec::new();
    };
    let setting = |key: &str, value: String, file| EnvSetting {
        key: key.to_owned(),
        value,
        file,
    };
    let others = match (&shared.service_variables, &assignment.access) {
        (
            ServiceVariables::Postgres {
                user,
                password,
                database,
            },
            Access::Database(access),
        ) => {
            let Ok(Some(secret)) = secrets.role_password(&access.role) else {
                return Vec::new();
            };
            vec![
                setting(user, access.role.clone(), SHARED_SECRET_FILE),
                setting(password, secret, SHARED_SECRET_FILE),
                setting(database, access.database.clone(), SHARED_BLOCK_FILE),
            ]
        }
        (ServiceVariables::Mailpit { web_port }, Access::Mailbox { web_port: port }) => {
            vec![setting(web_port, port.to_string(), SHARED_FILE)]
        }
        _ => return Vec::new(),
    };
    [
        setting(
            &shared.port_variable,
            assignment.port.to_string(),
            SHARED_FILE,
        ),
        setting(&shared.scale_variable, SCALE_OFF.to_owned(), SHARED_FILE),
    ]
    .into_iter()
    .chain(others)
    .collect()
}

/// The settings of the `.env.test` block: the server port, the credentials and
/// the test database. Empty while the use has no test database.
pub fn test_settings_of_use(shared: &SharedUse, secrets: &SecretStore) -> Vec<EnvSetting> {
    let (
        Some(database),
        ServiceVariables::Postgres {
            database: database_variable,
            ..
        },
    ) = (shared.test_database(), &shared.service_variables)
    else {
        return Vec::new();
    };
    settings_of_use(shared, secrets)
        .into_iter()
        .filter(|setting| setting.key != shared.scale_variable)
        .map(|setting| {
            if setting.key != *database_variable {
                return setting;
            }
            EnvSetting {
                value: database.to_owned(),
                ..setting
            }
        })
        .collect()
}

/// The settings of every switched use of `instance`.
pub fn settings_of(instance: &InstanceRecord, secrets: &SecretStore) -> Vec<EnvSetting> {
    instance
        .shared
        .iter()
        .flat_map(|shared| settings_of_use(shared, secrets))
        .collect()
}

/// `base` followed by the settings of the shared uses of `instance`, as the
/// `.env` block holds them, read with the secrets folder of this process. An
/// instance without a shared use costs nothing.
pub fn with_shared(base: &[EnvSetting], instance: &InstanceRecord) -> Vec<EnvSetting> {
    let mut settings = base.to_vec();
    if let Some(secrets) = secrets_of(instance) {
        settings.extend(settings_of(instance, &secrets));
    }
    settings
}

/// [`with_shared`] for a process environment: without the database name.
pub fn with_shared_for_process(base: &[EnvSetting], instance: &InstanceRecord) -> Vec<EnvSetting> {
    without_block_only(with_shared(base, instance))
}

fn without_block_only(mut settings: Vec<EnvSetting>) -> Vec<EnvSetting> {
    settings.retain(|setting| setting.file != SHARED_BLOCK_FILE);
    settings
}

/// The settings of the `.env.test` block of `instance`.
pub fn test_settings_of(instance: &InstanceRecord) -> Vec<EnvSetting> {
    let Some(secrets) = secrets_of(instance) else {
        return Vec::new();
    };
    instance
        .shared
        .iter()
        .flat_map(|shared| test_settings_of_use(shared, &secrets))
        .collect()
}

fn secrets_of(instance: &InstanceRecord) -> Option<SecretStore> {
    if instance.shared.is_empty() {
        return None;
    }
    let paths = DevslotPaths::from_process().ok()?;
    Some(SecretStore::in_state(paths.state_directory()))
}

/// Whether a setting may be printed by `ds env` and `ds info`.
pub fn is_printable(setting: &EnvSetting) -> bool {
    setting.file == SHARED_FILE
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::model::{SharedAssignment, SharedFamily, TestDatabase};

    fn switched(is_created: bool) -> SharedUse {
        SharedUse {
            service: "postgres".to_owned(),
            image: "postgres:18".to_owned(),
            family: SharedFamily::Postgres,
            port_variable: "DB_PORT".to_owned(),
            scale_variable: "POSTGRES_SCALE".to_owned(),
            service_variables: crate::shared::model::ServiceVariables::Postgres {
                user: "DB_USER".to_owned(),
                password: "DB_PASSWORD".to_owned(),
                database: "DB_NAME".to_owned(),
            },
            is_active: true,
            has_test_database: false,
            assignment: Some(SharedAssignment {
                server: "devslot-postgres-18".to_owned(),
                port: 20001,
                is_created,
                access: crate::shared::model::Access::Database(
                    crate::shared::model::DatabaseAccess {
                        database: "app".to_owned(),
                        role: "ds_app".to_owned(),
                        test: None,
                    },
                ),
            }),
        }
    }

    fn store() -> (tempfile::TempDir, SecretStore) {
        let directory = tempfile::tempdir().unwrap();
        let secrets = SecretStore::in_state(directory.path());
        (directory, secrets)
    }

    #[test]
    fn should_give_the_five_variables_when_the_database_exists() {
        let (_directory, secrets) = store();
        secrets.ensure_role_password("ds_app").unwrap();

        let settings = settings_of_use(&switched(true), &secrets);

        let keys: Vec<&str> = settings
            .iter()
            .map(|setting| setting.key.as_str())
            .collect();
        assert_eq!(
            keys,
            [
                "DB_PORT",
                "POSTGRES_SCALE",
                "DB_USER",
                "DB_PASSWORD",
                "DB_NAME"
            ]
        );
        assert_eq!(settings[0].value, "20001");
        assert_eq!(settings[1].value, "0");
    }

    #[test]
    fn should_give_nothing_when_the_database_is_not_created() {
        let (_directory, secrets) = store();
        secrets.ensure_role_password("ds_app").unwrap();

        assert_eq!(settings_of_use(&switched(false), &secrets), Vec::new());
    }

    #[test]
    fn should_give_nothing_when_the_password_is_missing() {
        let (_directory, secrets) = store();

        assert_eq!(settings_of_use(&switched(true), &secrets), Vec::new());
    }

    #[test]
    fn should_point_the_test_block_at_the_test_database_without_the_scale() {
        let (_directory, secrets) = store();
        secrets.ensure_role_password("ds_app").unwrap();
        let mut shared = switched(true);
        shared.has_test_database = true;
        let Access::Database(database) = &mut shared.assignment.as_mut().unwrap().access else {
            panic!("expected a database");
        };
        database.test = Some(TestDatabase {
            name: "app_test".to_owned(),
            is_created: true,
        });

        let settings = test_settings_of_use(&shared, &secrets);

        let keys: Vec<&str> = settings
            .iter()
            .map(|setting| setting.key.as_str())
            .collect();
        assert_eq!(keys, ["DB_PORT", "DB_USER", "DB_PASSWORD", "DB_NAME"]);
        assert_eq!(settings[3].value, "app_test");
    }

    #[test]
    fn should_never_put_the_database_name_in_a_process_environment() {
        let (_directory, secrets) = store();
        secrets.ensure_role_password("ds_app").unwrap();

        let keys: Vec<String> = without_block_only(settings_of_use(&switched(true), &secrets))
            .into_iter()
            .map(|setting| setting.key)
            .collect();

        assert_eq!(
            keys,
            ["DB_PORT", "POSTGRES_SCALE", "DB_USER", "DB_PASSWORD"]
        );
    }

    #[test]
    fn should_keep_the_credentials_out_of_the_printable_settings() {
        let (_directory, secrets) = store();
        secrets.ensure_role_password("ds_app").unwrap();

        let printable: Vec<String> = settings_of_use(&switched(true), &secrets)
            .into_iter()
            .filter(is_printable)
            .map(|setting| setting.key)
            .collect();

        assert_eq!(printable, ["DB_PORT", "POSTGRES_SCALE"]);
    }

    #[test]
    fn should_point_a_mailbox_service_at_both_server_ports_and_switch_its_own_off() {
        let (_directory, secrets) = store();
        let mut shared = switched(true);
        shared.scale_variable = "MAILPIT_SCALE".to_owned();
        shared.port_variable = "SMTP_PORT".to_owned();
        shared.service_variables = crate::shared::model::ServiceVariables::Mailpit {
            web_port: "UI_PORT".to_owned(),
        };
        shared.assignment.as_mut().unwrap().access = Access::Mailbox { web_port: 20002 };

        let settings = settings_of_use(&shared, &secrets);

        let pairs: Vec<(&str, &str)> = settings
            .iter()
            .map(|setting| (setting.key.as_str(), setting.value.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("SMTP_PORT", "20001"),
                ("MAILPIT_SCALE", "0"),
                ("UI_PORT", "20002")
            ]
        );
    }
}
