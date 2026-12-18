//! An in-memory Docker for the tests of the shared servers: containers,
//! volumes, and a Postgres that understands the few statements devslot sends.

use std::cell::RefCell;
use std::collections::BTreeMap;

use super::docker::{
    ContainerStatus, Readiness, ServerSpec, SharedDocker, SqlTarget, server_environment,
};
use super::error::SharedError;
use super::secrets::Login;

#[derive(Debug, Default)]
pub(crate) struct FakeState {
    pub containers: BTreeMap<String, (bool, Option<String>)>,
    pub volumes: BTreeMap<String, Option<String>>,
    pub roles: BTreeMap<String, (String, String)>,
    pub databases: BTreeMap<String, String>,
    pub calls: Vec<String>,
    pub is_ready: bool,
    pub failing_sql: Option<String>,
    /// `docker run` leaves a container that never started, as on a taken port.
    pub is_creation_failing: bool,
}

#[derive(Debug)]
pub(crate) struct FakeDocker {
    pub state: RefCell<FakeState>,
}

impl FakeDocker {
    pub fn new() -> Self {
        Self {
            state: RefCell::new(FakeState {
                is_ready: true,
                ..FakeState::default()
            }),
        }
    }

    pub fn calls(&self) -> Vec<String> {
        self.state.borrow().calls.clone()
    }

    pub fn has_database(&self, name: &str) -> bool {
        self.state.borrow().databases.contains_key(name)
    }

    pub fn has_role(&self, name: &str) -> bool {
        self.state.borrow().roles.contains_key(name)
    }
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let length = text[from..].find(end)?;
    Some(&text[from..from + length])
}

impl FakeState {
    fn probe(&self, sql: &str) -> String {
        let role = between(sql, "rolname = '", "'").unwrap_or_default();
        let database = between(sql, "datname = '", "'").unwrap_or_default();
        let (has_role, marker) = self
            .roles
            .get(role)
            .map_or((0, String::new()), |(marker, _)| (1, marker.clone()));
        let (has_database, owner) = self
            .databases
            .get(database)
            .map_or((0, String::new()), |owner| (1, owner.clone()));
        format!("{has_role}|{marker}|{has_database}|{owner}\n")
    }

    /// As the official image does at its first start: the database is named
    /// after the superuser unless `POSTGRES_DB` says otherwise.
    fn create_initial_database(&mut self, environment: &[(&str, &str)]) {
        let value_of = |wanted: &str| {
            environment
                .iter()
                .find_map(|(name, value)| (*name == wanted).then_some(*value))
        };
        let user = value_of("POSTGRES_USER").unwrap_or("postgres");
        let database = value_of("POSTGRES_DB").unwrap_or(user);
        if database != "postgres" {
            self.databases.insert(database.to_owned(), user.to_owned());
        }
    }

    fn apply(&mut self, sql: &str) -> String {
        if sql.contains("FROM pg_roles WHERE rolname") {
            return self.probe(sql);
        }
        if sql.contains("NOT datistemplate") {
            return format!("{}\n", self.databases.len());
        }
        for statement in sql.split(";\n") {
            self.apply_statement(statement);
        }
        String::new()
    }

    fn apply_statement(&mut self, statement: &str) {
        if let Some(role) = between(statement, "CREATE ROLE \"", "\"") {
            let password = between(statement, "PASSWORD '", "'").unwrap_or_default();
            self.roles
                .insert(role.to_owned(), (String::new(), password.to_owned()));
        }
        if let Some(role) = between(statement, "COMMENT ON ROLE \"", "\"") {
            let marker = between(statement, "IS '", "'").unwrap_or_default();
            if let Some(entry) = self.roles.get_mut(role) {
                entry.0 = marker.to_owned();
            }
        }
        if let Some(role) = between(statement, "ALTER ROLE \"", "\"") {
            let password = between(statement, "PASSWORD '", "'").unwrap_or_default();
            if let Some(entry) = self.roles.get_mut(role) {
                entry.1 = password.to_owned();
            }
        }
        if let Some(database) = between(statement, "CREATE DATABASE \"", "\"") {
            let owner = between(statement, "OWNER \"", "\"").unwrap_or_default();
            self.databases.insert(database.to_owned(), owner.to_owned());
        }
        if let Some(database) = between(statement, "DROP DATABASE IF EXISTS \"", "\"") {
            self.databases.remove(database);
        }
        if let Some(role) = between(statement, "DROP ROLE IF EXISTS \"", "\"") {
            self.roles.remove(role);
        }
    }
}

impl SharedDocker for FakeDocker {
    fn status(&self, name: &str) -> Result<ContainerStatus, SharedError> {
        let state = self.state.borrow();
        Ok(match state.containers.get(name) {
            None => ContainerStatus::Missing,
            Some((true, identity)) => ContainerStatus::Running {
                identity: identity.clone(),
            },
            Some((false, identity)) => ContainerStatus::Stopped {
                identity: identity.clone(),
            },
        })
    }

    fn volume_path(&self, _image: &str) -> Result<String, SharedError> {
        Ok("/var/lib/postgresql".to_owned())
    }

    fn create(&self, spec: &ServerSpec, superuser: Option<&Login>) -> Result<(), SharedError> {
        let mut state = self.state.borrow_mut();
        if let Some(superuser) = superuser {
            state.create_initial_database(&server_environment(superuser));
        }
        let ports: Vec<String> = spec
            .ports
            .iter()
            .map(|(host, _)| host.to_string())
            .collect();
        state
            .calls
            .push(format!("create {} on {}", spec.name, ports.join(" and ")));
        let is_started = !state.is_creation_failing;
        state
            .containers
            .insert(spec.name.clone(), (is_started, Some(spec.identity.clone())));
        if is_started {
            Ok(())
        } else {
            Err(SharedError::Failed { step: "run" })
        }
    }

    fn start(&self, name: &str) -> Result<(), SharedError> {
        let mut state = self.state.borrow_mut();
        state.calls.push(format!("start {name}"));
        if let Some(entry) = state.containers.get_mut(name) {
            entry.0 = true;
        }
        Ok(())
    }

    fn restart(&self, name: &str) -> Result<(), SharedError> {
        self.state
            .borrow_mut()
            .calls
            .push(format!("restart {name}"));
        Ok(())
    }

    fn is_ready(&self, _name: &str, _readiness: Readiness<'_>) -> bool {
        self.state.borrow().is_ready
    }

    fn run_sql(&self, target: &SqlTarget<'_>, sql: &str) -> Result<String, SharedError> {
        let mut state = self.state.borrow_mut();
        if let Some(failing) = &state.failing_sql
            && sql.contains(failing.as_str())
        {
            return Err(SharedError::Failed { step: "exec psql" });
        }
        state.calls.push(format!("sql on {}", target.server));
        Ok(state.apply(sql))
    }

    fn open_shell(&self, target: &SqlTarget<'_>, _image: &str) -> Result<u8, SharedError> {
        self.state
            .borrow_mut()
            .calls
            .push(format!("shell {} {}", target.server, target.database));
        Ok(0)
    }

    fn remove_container(&self, name: &str) -> Result<(), SharedError> {
        let mut state = self.state.borrow_mut();
        state.calls.push(format!("rm {name}"));
        state.containers.remove(name);
        Ok(())
    }

    fn volume_identity(&self, name: &str) -> Result<Option<Option<String>>, SharedError> {
        Ok(self.state.borrow().volumes.get(name).cloned())
    }

    fn create_volume(&self, name: &str, identity: &str) -> Result<(), SharedError> {
        self.state
            .borrow_mut()
            .volumes
            .insert(name.to_owned(), Some(identity.to_owned()));
        Ok(())
    }

    fn remove_volume(&self, name: &str) -> Result<(), SharedError> {
        let mut state = self.state.borrow_mut();
        state.calls.push(format!("volume rm {name}"));
        state.volumes.remove(name);
        state.databases.clear();
        state.roles.clear();
        Ok(())
    }
}
