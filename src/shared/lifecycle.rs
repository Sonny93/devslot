//! What the commands that start, reset and remove an instance do on the shared
//! servers. The registry lock is only held to read and write the registry,
//! never while Docker pulls an image or a server starts: a lock file per
//! server serializes the work on one server.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use crate::allocation::PortProbe;
use crate::global_config::SlotGeometry;
use crate::paths::DevslotPaths;
use crate::registry::RegistryError;
use crate::registry::lock::RegistryLock;
use crate::registry::record::{InstanceRecord, Registry, RegistryChange};
use crate::registry::store::RegistryStore;

use super::docker::{SharedDocker, SqlTarget};
use super::error::SharedError;
use super::model::{
    Access, DatabaseAccess, SharedAssignment, SharedFamily, SharedServerRecord, SharedUse,
    TestDatabase,
};
use super::names;
use super::secrets::{Login, SecretStore};
use super::server::{self, ServerContext};

const REGISTRY_LOCK_TIMEOUT: Duration = Duration::from_secs(5);
/// Longer than a pull, a creation and the wait for readiness put together.
pub const SERVER_LOCK_TIMEOUT: Duration = Duration::from_secs(420);
const QUIET_LOCK_WAIT: Duration = Duration::from_secs(2);
const SERVER_PORT_SLOT: u32 = 0;

/// What the lifecycle needs from the machine.
pub struct Lifecycle<'a> {
    /// The registry.
    pub store: &'a RegistryStore,
    /// Where the files live.
    pub paths: &'a DevslotPaths,
    /// How the port range is cut; slot 0 holds the server ports.
    pub slots: SlotGeometry,
    /// The Docker calls.
    pub docker: &'a dyn SharedDocker,
    /// Whether a port is free on the machine.
    pub probe: &'a dyn PortProbe,
    /// How long a server may take to accept connections.
    pub ready_timeout: Duration,
    /// How long to wait for another command working on the same server.
    pub lock_timeout: Duration,
}

/// What the preparation of an instance did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    /// The instance as the registry now holds it.
    pub instance: InstanceRecord,
    /// Whether a database was created for the first time: the app sees an
    /// empty database, and the old volume of the compose service stays.
    pub is_first_activation: bool,
}

type Pending = Vec<(SharedServerRecord, SharedAssignment)>;

/// What `ds shared reset` emptied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerReset {
    /// This many databases were made again.
    Databases(usize),
    /// The common inbox of a mailpit server.
    Mailbox,
}

impl Lifecycle<'_> {
    fn state_directory(&self) -> &Path {
        self.paths.state_directory()
    }

    fn identity(&self) -> String {
        names::registry_identity(&self.paths.registry_file)
    }

    fn with_server<T>(
        &self,
        server_name: &str,
        action: impl FnOnce(&ServerContext<'_>) -> Result<T, SharedError>,
    ) -> Result<T, SharedError> {
        let _lock = self.lock_server(server_name)?;
        let secrets = SecretStore::in_state(self.state_directory());
        let identity = self.identity();
        action(&ServerContext {
            docker: self.docker,
            secrets: &secrets,
            identity: &identity,
            ready_timeout: self.ready_timeout,
        })
    }

    fn lock_server(&self, server_name: &str) -> Result<RegistryLock, SharedError> {
        let lock_file = self
            .state_directory()
            .join(format!("shared-{server_name}.lock"));
        let quiet_wait = QUIET_LOCK_WAIT.min(self.lock_timeout);
        match RegistryLock::acquire(&lock_file, quiet_wait) {
            Err(RegistryError::LockTimeout { .. }) => {}
            acquired => return Ok(acquired?),
        }
        eprintln!("ds: waiting for another ds command working on {server_name}");
        match RegistryLock::acquire(&lock_file, self.lock_timeout.saturating_sub(quiet_wait)) {
            Err(RegistryError::LockTimeout { .. }) => Err(SharedError::Refused(format!(
                "another ds command is still working on {server_name}; run this again once it is done"
            ))),
            acquired => Ok(acquired?),
        }
    }

    /// Makes sure every active shared use of the instance at `path` has a
    /// running server and a database, and records it. `None` when the registry
    /// does not know the path.
    pub fn prepare_instance(&self, path: &Path) -> Result<Option<Prepared>, SharedError> {
        let Some(pending) = self.assign(path)? else {
            return Ok(None);
        };
        let mut activated = Vec::new();
        for (server_record, assignment) in pending {
            if let Some(current) = self.activate(path, &server_record, &assignment)? {
                let assignment = pointed_at(assignment, &current);
                activated.push((server_record, assignment));
            }
        }
        let pending = activated;
        let is_first_activation = pending.iter().any(|(_, assignment)| {
            !assignment.is_created && assignment.database_access().is_some()
        });
        let instance = self.mark_created(path, &pending)?;
        Ok(instance.map(|instance| Prepared {
            instance,
            is_first_activation,
        }))
    }

    fn assign(&self, path: &Path) -> Result<Option<Pending>, SharedError> {
        self.store.locked(REGISTRY_LOCK_TIMEOUT, |locked| {
            let Some(mut instance) = locked.registry().find(path).cloned() else {
                return Ok(None);
            };
            let mut pending = Vec::new();
            for index in 0..instance.shared.len() {
                let shared = &instance.shared[index];
                if !shared.is_active || shared.is_complete() {
                    continue;
                }
                let (server_record, assignment) =
                    self.choose(locked.registry(), &instance, shared)?;
                locked.apply(&[RegistryChange::SaveSharedServer(server_record.clone())])?;
                instance.shared[index].assignment = Some(assignment.clone());
                pending.push((server_record, assignment));
            }
            locked.apply(&[RegistryChange::SaveInstance(instance)])?;
            Ok(Some(pending))
        })
    }

    /// The server once it holds what the instance needs, `None` when the
    /// instance gave it up while this waited for the server.
    fn activate(
        &self,
        path: &Path,
        server_record: &SharedServerRecord,
        assignment: &SharedAssignment,
    ) -> Result<Option<SharedServerRecord>, SharedError> {
        self.with_server(&server_record.name, |context| {
            if !is_held(&self.store.read()?, path, assignment) {
                return Ok(None);
            }
            let current = self.registered_server(server_record)?;
            server::ensure_running(context, &current)
                .and_then(|()| server::provision(context, &current, assignment))
                .inspect_err(|_| {
                    let _ = self.forget_unstarted_server(context, &current);
                })?;
            Ok(Some(current))
        })
    }

    /// The record of the server as the registry holds it now, saved again when
    /// the failure of another instance forgot it in the meantime, on other
    /// ports when a new server took its own since.
    fn registered_server(
        &self,
        server_record: &SharedServerRecord,
    ) -> Result<SharedServerRecord, SharedError> {
        self.store.locked(REGISTRY_LOCK_TIMEOUT, |locked| {
            if let Some(current) = locked.registry().shared_server(&server_record.name) {
                return Ok(current.clone());
            }
            let is_port_taken = published_ports(locked.registry())
                .any(|port| port == server_record.port || Some(port) == server_record.web_port);
            let restored = if is_port_taken {
                let (port, web_port) =
                    self.free_server_ports(locked.registry(), shared_web(server_record))?;
                SharedServerRecord {
                    port,
                    web_port,
                    ..server_record.clone()
                }
            } else {
                server_record.clone()
            };
            locked.apply(&[RegistryChange::SaveSharedServer(restored.clone())])?;
            Ok(restored)
        })
    }

    /// Forgets a server that could not be started and holds nothing, so the
    /// next try picks its port again. The caller holds the server lock.
    fn forget_unstarted_server(
        &self,
        context: &ServerContext<'_>,
        server_record: &SharedServerRecord,
    ) -> Result<(), SharedError> {
        if !server::is_gone(context, server_record)? {
            return Ok(());
        }
        let name = &server_record.name;
        self.store.locked(REGISTRY_LOCK_TIMEOUT, |locked| {
            if !has_created_database(locked.registry(), name) {
                locked.apply(&[RegistryChange::RemoveSharedServer(name.clone())])?;
            }
            Ok(())
        })
    }

    /// Starts the servers of the switched uses of `instance` that are not
    /// running, and makes their databases again when they are missing, a lost
    /// volume of a running server included.
    pub fn ensure_servers(&self, instance: &InstanceRecord) -> Result<(), SharedError> {
        for assignment in switched_assignments(instance) {
            self.with_server(&assignment.server, |context| {
                let Some(server_record) = self.held_server(&instance.path, &assignment)? else {
                    return Ok(());
                };
                server::ensure_running(context, &server_record)?;
                if server::is_provisioned(context, &server_record, &assignment)? {
                    return Ok(());
                }
                server::provision(context, &server_record, &assignment)
            })?;
        }
        Ok(())
    }

    fn choose(
        &self,
        registry: &Registry,
        instance: &InstanceRecord,
        shared: &SharedUse,
    ) -> Result<(SharedServerRecord, SharedAssignment), SharedError> {
        let server_record = self.server_for(registry, shared)?;
        let known = shared
            .assignment
            .clone()
            .filter(|assignment| assignment.server == server_record.name);
        let assignment = match known {
            Some(assignment) => pointed_at(assignment, &server_record),
            None => new_assignment(registry, instance, shared, &server_record),
        };
        let assignment = with_test_name(registry, instance, shared, assignment);
        Ok((server_record, assignment))
    }

    fn server_for(
        &self,
        registry: &Registry,
        shared: &SharedUse,
    ) -> Result<SharedServerRecord, SharedError> {
        let base = names::server_name(shared.family, &shared.image)
            .ok_or_else(|| SharedError::Refused(format!("{} has no exact tag", shared.image)))?;
        let name = match registry.shared_server(&base) {
            Some(existing) if existing.image != shared.image => {
                names::server_name_with_hash(&base, &shared.image)
            }
            _ => base,
        };
        if let Some(existing) = registry.shared_server(&name) {
            if existing.image != shared.image {
                return Err(SharedError::Refused(format!(
                    "{name} already runs another image than {}",
                    shared.image
                )));
            }
            return Ok(existing.clone());
        }
        let has_web_page = shared.family.web_container_port().is_some();
        let (port, web_port) = self.free_server_ports(registry, has_web_page)?;
        Ok(SharedServerRecord {
            volume: names::volume_name(&name),
            port,
            web_port,
            target: shared.family.container_port(),
            image: shared.image.clone(),
            family: shared.family,
            name,
        })
    }

    /// The port of a new server, and a second one for its web page.
    fn free_server_ports(
        &self,
        registry: &Registry,
        has_web_page: bool,
    ) -> Result<(u16, Option<u16>), SharedError> {
        let port = self.free_server_port(registry, None)?;
        let web_port = has_web_page
            .then(|| self.free_server_port(registry, Some(port)))
            .transpose()?;
        Ok((port, web_port))
    }

    fn free_server_port(
        &self,
        registry: &Registry,
        excluded: Option<u16>,
    ) -> Result<u16, SharedError> {
        let range = self
            .slots
            .range_of(SERVER_PORT_SLOT)
            .ok_or(SharedError::NoServerPort)?;
        let taken: Vec<u16> = published_ports(registry)
            .chain(registry.held_ports())
            .chain(excluded)
            .collect();
        range
            .ports()
            .find(|port| !taken.contains(port) && self.probe.is_free(*port))
            .ok_or(SharedError::NoServerPort)
    }

    fn mark_created(
        &self,
        path: &Path,
        pending: &Pending,
    ) -> Result<Option<InstanceRecord>, SharedError> {
        self.store.locked(REGISTRY_LOCK_TIMEOUT, |locked| {
            let Some(instance) = locked.registry().find(path).cloned() else {
                return Ok(None);
            };
            let uses = instance
                .shared
                .iter()
                .cloned()
                .map(|shared| mark_if_pending(shared, pending))
                .collect();
            let updated = InstanceRecord {
                shared: uses,
                ..instance
            };
            locked.apply(&[RegistryChange::SaveInstance(updated.clone())])?;
            Ok(Some(updated))
        })
    }

    /// Recreates the empty database of every switched use of `instance`; the
    /// count of databases recreated.
    pub fn reset_instance(&self, instance: &InstanceRecord) -> Result<usize, SharedError> {
        let mut count = 0;
        for assignment in switched_assignments(instance)
            .into_iter()
            .filter(|assignment| assignment.database_access().is_some())
        {
            let is_reset = self.with_server(&assignment.server, |context| {
                let Some(server_record) = self.held_server(&instance.path, &assignment)? else {
                    return Ok(false);
                };
                server::ensure_running(context, &server_record)?;
                server::recreate_database(context, &server_record, &assignment)?;
                Ok(true)
            })?;
            count += usize::from(is_reset);
        }
        Ok(count)
    }

    /// Restarts the container of the server called `name`, creating or
    /// starting it first when it is not there.
    pub fn restart_server(&self, name: &str) -> Result<(), SharedError> {
        self.known_server(name)?;
        self.with_server(name, |context| {
            let server_record = self.known_server(name)?;
            server::ensure_running(context, &server_record)?;
            context.docker.restart(name)?;
            server::ensure_running(context, &server_record)
        })
    }

    /// Empties the server called `name`: the empty database of every instance
    /// that uses it is made again, or its common inbox is emptied.
    pub fn reset_server(&self, name: &str) -> Result<ServerReset, SharedError> {
        if self.known_server(name)?.family == SharedFamily::Mailpit {
            self.with_server(name, |context| {
                server::empty_mailbox(context, &self.known_server(name)?)
            })?;
            return Ok(ServerReset::Mailbox);
        }
        let registry = self.store.read()?;
        let mut count = 0;
        for user in registry.users_of_server(name) {
            let on_server = InstanceRecord {
                shared: user
                    .shared
                    .iter()
                    .filter(|shared| {
                        shared
                            .assignment
                            .as_ref()
                            .is_some_and(|assignment| assignment.server == name)
                    })
                    .cloned()
                    .collect(),
                ..user.clone()
            };
            count += self.reset_instance(&on_server)?;
        }
        Ok(ServerReset::Databases(count))
    }

    /// Opens `psql` on the database of the shared use of `instance` that
    /// `service` names, or the only one when `service` is `None`.
    pub fn open_shell(
        &self,
        instance: &InstanceRecord,
        service: Option<&str>,
    ) -> Result<u8, SharedError> {
        let mut switched = instance
            .shared
            .iter()
            .filter(|shared| shared.is_switched() && holds_database(shared))
            .filter(|shared| service.is_none_or(|name| shared.service == name));
        let (Some(shared), None) = (switched.next(), switched.next()) else {
            return Err(SharedError::Refused(
                "name the service: this instance has no database on a shared server, or several"
                    .to_owned(),
            ));
        };
        let Some((assignment, database)) = shared
            .assignment
            .as_ref()
            .and_then(|assignment| Some((assignment, assignment.database_access()?)))
        else {
            return Err(SharedError::Refused("no database was created".to_owned()));
        };
        let secrets = SecretStore::in_state(self.state_directory());
        let password = secrets.role_password(&database.role)?.ok_or_else(|| {
            SharedError::Refused("the password of this database is missing; run ds up".to_owned())
        })?;
        let login = Login {
            user: database.role.clone(),
            password,
        };
        self.known_server(&assignment.server)?;
        let server_record = self.with_server(&assignment.server, |context| {
            let server_record = self
                .held_server(&instance.path, assignment)?
                .ok_or_else(|| {
                    SharedError::Refused(
                        "the database was removed in the meantime; run ds up".to_owned(),
                    )
                })?;
            server::ensure_running(context, &server_record)?;
            Ok(server_record)
        })?;
        let target = SqlTarget {
            server: &assignment.server,
            login: &login,
            database: &database.database,
        };
        self.docker.open_shell(&target, &server_record.image)
    }

    /// The server of `assignment` while the instance at `path` still holds it.
    /// Called under the server lock: a removal may have finished while the
    /// caller waited, and what it removed must not be made again.
    fn held_server(
        &self,
        path: &Path,
        assignment: &SharedAssignment,
    ) -> Result<Option<SharedServerRecord>, SharedError> {
        let registry = self.store.read()?;
        if !is_held(&registry, path, assignment) {
            return Ok(None);
        }
        Ok(registry.shared_server(&assignment.server).cloned())
    }

    fn known_server(&self, name: &str) -> Result<SharedServerRecord, SharedError> {
        self.store
            .read()?
            .shared_server(name)
            .cloned()
            .ok_or_else(|| SharedError::Refused(format!("no shared server is called {name}")))
    }

    /// Drops the database and the role of every use of `instance`, then
    /// removes the servers no instance uses any more that hold no database.
    /// An error leaves the registry entry in place so the removal can run
    /// again.
    pub fn release_instance(&self, instance: &InstanceRecord) -> Result<(), SharedError> {
        let registry = self.store.read()?;
        let server_names: BTreeSet<&str> = instance
            .shared
            .iter()
            .filter_map(|shared| shared.assignment.as_ref())
            .map(|assignment| assignment.server.as_str())
            .collect();
        for name in server_names {
            let Some(server_record) = registry.shared_server(name) else {
                continue;
            };
            self.release_from_server(instance, server_record)?;
        }
        Ok(())
    }

    /// Everything happens under the server lock, so of two instances leaving
    /// at once the second one sees the first gone and removes the server.
    fn release_from_server(
        &self,
        instance: &InstanceRecord,
        server_record: &SharedServerRecord,
    ) -> Result<(), SharedError> {
        let name = &server_record.name;
        self.with_server(name, |context| {
            for assignment in instance
                .shared
                .iter()
                .filter_map(|shared| shared.assignment.as_ref())
                .filter(|assignment| &assignment.server == name)
            {
                server::drop_assignment(context, server_record, assignment)?;
                if let Some(database) = assignment.database_access() {
                    context.secrets.forget_role_password(&database.role)?;
                }
            }
            let is_removed = !is_used_by_other(&self.store.read()?, name, &instance.path)
                && remove_when_empty(context, server_record)?;
            self.forget_release(name, &instance.path, is_removed)
        })
    }

    fn forget_release(
        &self,
        server_name: &str,
        leaving: &Path,
        is_removed: bool,
    ) -> Result<(), SharedError> {
        self.store.locked(REGISTRY_LOCK_TIMEOUT, |locked| {
            if let Some(mut instance) = locked.registry().find(leaving).cloned() {
                for shared in &mut instance.shared {
                    shared
                        .assignment
                        .take_if(|assignment| assignment.server == server_name);
                }
                locked.apply(&[RegistryChange::SaveInstance(instance)])?;
            }
            if is_removed && !is_used_by_other(locked.registry(), server_name, leaving) {
                locked.apply(&[RegistryChange::RemoveSharedServer(server_name.to_owned())])?;
            }
            Ok(())
        })
    }
}

/// Whether the server is gone after this: it was not there, is not this
/// registry's, or held no database.
fn remove_when_empty(
    context: &ServerContext<'_>,
    server_record: &SharedServerRecord,
) -> Result<bool, SharedError> {
    if server::is_gone(context, server_record)? || server::is_foreign(context, server_record)? {
        return Ok(true);
    }
    if !server::is_empty(context, server_record)? {
        return Ok(false);
    }
    server::remove(context, server_record)?;
    Ok(true)
}

fn is_held(registry: &Registry, path: &Path, assignment: &SharedAssignment) -> bool {
    registry.find(path).is_some_and(|instance| {
        instance
            .shared
            .iter()
            .filter_map(|shared| shared.assignment.as_ref())
            .any(|held| {
                held.server == assignment.server && database_of(held) == database_of(assignment)
            })
    })
}

fn is_used_by_other(registry: &Registry, server_name: &str, leaving: &Path) -> bool {
    registry
        .users_of_server(server_name)
        .any(|user| user.path != leaving)
}

fn has_created_database(registry: &Registry, server_name: &str) -> bool {
    registry
        .users_of_server(server_name)
        .flat_map(|user| user.shared.iter())
        .filter_map(|shared| shared.assignment.as_ref())
        .any(|assignment| assignment.server == server_name && assignment.is_created)
}

/// The assignments of the switched uses, without a test database that was
/// never created: preparing the instance creates it.
fn switched_assignments(instance: &InstanceRecord) -> Vec<SharedAssignment> {
    instance
        .shared
        .iter()
        .filter(|shared| shared.is_switched())
        .filter_map(|shared| shared.assignment.clone())
        .map(without_missing_test_database)
        .collect()
}

fn without_missing_test_database(mut assignment: SharedAssignment) -> SharedAssignment {
    if let Access::Database(database) = &mut assignment.access {
        database.test.take_if(|test| !test.is_created);
    }
    assignment
}

fn database_of(assignment: &SharedAssignment) -> Option<&str> {
    assignment
        .database_access()
        .map(|database| database.database.as_str())
}

fn holds_database(shared: &SharedUse) -> bool {
    shared
        .assignment
        .as_ref()
        .is_some_and(|assignment| assignment.database_access().is_some())
}

/// Every port a shared server publishes.
fn published_ports(registry: &Registry) -> impl Iterator<Item = u16> {
    registry
        .shared_servers
        .iter()
        .flat_map(|server| std::iter::once(server.port).chain(server.web_port))
}

const fn shared_web(server_record: &SharedServerRecord) -> bool {
    server_record.web_port.is_some()
}

/// `assignment` with the ports `server_record` publishes.
fn pointed_at(
    assignment: SharedAssignment,
    server_record: &SharedServerRecord,
) -> SharedAssignment {
    let access = match (assignment.access, server_record.web_port) {
        (Access::Mailbox { .. }, Some(web_port)) => Access::Mailbox { web_port },
        (access, _) => access,
    };
    SharedAssignment {
        port: server_record.port,
        access,
        ..assignment
    }
}

/// The databases and roles held on any server, those of `instance` included.
fn taken_names<'a>(registry: &'a Registry, instance: &'a InstanceRecord) -> Vec<&'a str> {
    registry
        .instances
        .iter()
        .filter(|other| other.path != instance.path)
        .chain([instance])
        .flat_map(|user| user.shared.iter())
        .filter_map(|known| known.assignment.as_ref())
        .filter_map(SharedAssignment::database_access)
        .flat_map(|database| database.databases().chain([database.role.as_str()]))
        .collect()
}

fn owners_of(instance: &InstanceRecord, shared: &SharedUse) -> [String; 2] {
    let path = instance.path.display().to_string();
    [path.clone(), format!("{path}:{}", shared.service)]
}

/// Names no other use holds, on any server: the password of a role is stored
/// under its name, and two services of one instance must not share data.
fn new_assignment(
    registry: &Registry,
    instance: &InstanceRecord,
    shared: &SharedUse,
    server_record: &SharedServerRecord,
) -> SharedAssignment {
    let access = match server_record.web_port {
        Some(web_port) => Access::Mailbox { web_port },
        None => Access::Database(new_database_access(registry, instance, shared)),
    };
    SharedAssignment {
        server: server_record.name.clone(),
        port: server_record.port,
        is_created: false,
        access,
    }
}

fn new_database_access(
    registry: &Registry,
    instance: &InstanceRecord,
    shared: &SharedUse,
) -> DatabaseAccess {
    let taken = taken_names(registry, instance);
    let owner = owners_of(instance, shared);
    DatabaseAccess {
        database: unique(names::database_name(&instance.name), &owner, &taken),
        role: unique(names::role_name(&instance.name), &owner, &taken),
        test: None,
    }
}

/// `assignment` with a name for its test database when the use needs one and
/// it has none yet.
fn with_test_name(
    registry: &Registry,
    instance: &InstanceRecord,
    shared: &SharedUse,
    mut assignment: SharedAssignment,
) -> SharedAssignment {
    if let Access::Database(database) = &mut assignment.access
        && shared.has_test_database
        && database.test.is_none()
    {
        database.test = Some(new_test_database(registry, instance, shared, database));
    }
    assignment
}

fn new_test_database(
    registry: &Registry,
    instance: &InstanceRecord,
    shared: &SharedUse,
    access: &DatabaseAccess,
) -> TestDatabase {
    let mut taken = taken_names(registry, instance);
    taken.extend([access.database.as_str(), access.role.as_str()]);
    let plain = names::test_database_name(&access.database);
    let name = std::iter::once(plain.clone())
        .chain(
            owners_of(instance, shared)
                .iter()
                .map(|owner| names::hashed_test_database_name(&access.database, owner)),
        )
        .find(|name| !taken.contains(&name.as_str()))
        .unwrap_or(plain);
    TestDatabase {
        name,
        is_created: false,
    }
}

fn unique(candidate: String, owners: &[String], taken: &[&str]) -> String {
    let hashed = owners
        .iter()
        .map(|owner| names::with_hash(&candidate, owner));
    std::iter::once(candidate.clone())
        .chain(hashed)
        .find(|name| !taken.contains(&name.as_str()))
        .unwrap_or(candidate)
}

fn mark_if_pending(shared: SharedUse, pending: &Pending) -> SharedUse {
    let Some(assignment) = shared.assignment.clone() else {
        return shared;
    };
    let done = pending.iter().find(|(_, done)| {
        done.server == assignment.server
            && database_of(done) == database_of(&assignment)
            && role_of(done) == role_of(&assignment)
    });
    let Some((_, done)) = done else {
        return shared;
    };
    SharedUse {
        assignment: Some(SharedAssignment {
            port: done.port,
            is_created: true,
            access: created_access(assignment.access, &done.access),
            ..assignment
        }),
        ..shared
    }
}

fn role_of(assignment: &SharedAssignment) -> Option<&str> {
    assignment
        .database_access()
        .map(|database| database.role.as_str())
}

/// `known` once `done` was made on the server.
fn created_access(known: Access, done: &Access) -> Access {
    let Access::Database(database) = known else {
        return done.clone();
    };
    let made_test = match done {
        Access::Database(made) => made.test.as_ref(),
        Access::Mailbox { .. } => None,
    };
    Access::Database(DatabaseAccess {
        test: database.test.map(|test| TestDatabase {
            is_created: test.is_created || made_test.is_some_and(|made| made.name == test.name),
            ..test
        }),
        ..database
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::shared::fake::FakeDocker;
    use crate::worktree_note::WorktreeNote;

    struct AllFree;

    impl PortProbe for AllFree {
        fn is_free(&self, _port: u16) -> bool {
            true
        }
    }

    struct BusyPorts(Vec<u16>);

    impl PortProbe for BusyPorts {
        fn is_free(&self, port: u16) -> bool {
            !self.0.contains(&port)
        }
    }

    struct Machine {
        store: RegistryStore,
        paths: DevslotPaths,
        docker: FakeDocker,
        _directory: tempfile::TempDir,
    }

    impl Machine {
        fn new() -> Self {
            let directory = tempfile::tempdir().unwrap();
            let paths = crate::paths::DevslotPaths::from_variables(&crate::paths::PathVariables {
                config_home: Some(directory.path().join("config").into()),
                state_home: Some(directory.path().join("state").into()),
                home: None,
            })
            .unwrap();
            Self {
                store: RegistryStore::new(paths.clone()),
                paths,
                docker: FakeDocker::new(),
                _directory: directory,
            }
        }

        fn lifecycle<'a>(&'a self, probe: &'a dyn PortProbe) -> Lifecycle<'a> {
            Lifecycle {
                store: &self.store,
                paths: &self.paths,
                slots: SlotGeometry::default(),
                docker: &self.docker,
                probe,
                lock_timeout: Duration::from_secs(5),
                ready_timeout: Duration::from_millis(50),
            }
        }

        fn register(&self, name: &str, image: &str) -> PathBuf {
            let path = PathBuf::from(format!("/work/{name}"));
            let slot = u32::try_from(self.store.read().unwrap().instances.len()).unwrap() + 1;
            let record = instance(name, &path, image, slot);
            self.store
                .locked(Duration::from_secs(5), |locked| {
                    locked.apply(&[RegistryChange::SaveInstance(record)])
                })
                .unwrap();
            path
        }

        /// Starts `run` while the lock of `server` is held, then lets
        /// `change` alter the registry as the command holding the lock would,
        /// once `run` had the time to read it and wait.
        fn race<T>(
            &self,
            server: &str,
            change: impl FnOnce(&RegistryStore) + Send,
            run: impl FnOnce(&Lifecycle<'_>) -> T,
        ) -> T {
            let lock_file = self
                .paths
                .state_directory()
                .join(format!("shared-{server}.lock"));
            let held = RegistryLock::acquire(&lock_file, Duration::from_secs(5)).unwrap();
            let paths = self.paths.clone();
            std::thread::scope(|scope| {
                scope.spawn(move || {
                    std::thread::sleep(Duration::from_millis(300));
                    change(&RegistryStore::new(paths));
                    drop(held);
                });
                run(&self.lifecycle(&AllFree))
            })
        }

        fn add_use(&self, path: &Path, service: &str, image: &str) {
            let mut record = self.instance(path);
            record.shared.push(SharedUse {
                service: service.to_owned(),
                image: image.to_owned(),
                ..record.shared[0].clone()
            });
            self.store
                .locked(Duration::from_secs(5), |locked| {
                    locked.apply(&[RegistryChange::SaveInstance(record)])
                })
                .unwrap();
        }

        fn instance(&self, path: &Path) -> InstanceRecord {
            self.store.read().unwrap().find(path).cloned().unwrap()
        }
    }

    fn database_in(assignment: &SharedAssignment) -> &DatabaseAccess {
        assignment.database_access().unwrap()
    }

    fn instance(name: &str, path: &Path, image: &str, slot: u32) -> InstanceRecord {
        let first = SlotGeometry::default().range_of(slot).unwrap();
        InstanceRecord {
            path: path.to_path_buf(),
            name: name.to_owned(),
            slot,
            range: first,
            ports: Vec::new(),
            host: format!("{name}.localhost"),
            web_port_variable: None,
            origin: None,
            services: None,
            shared: vec![SharedUse {
                service: "postgres".to_owned(),
                image: image.to_owned(),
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
                assignment: None,
            }],
            is_host_unsaved: false,
            note: WorktreeNote::default(),
        }
    }

    fn assignment_of(instance: &InstanceRecord) -> SharedAssignment {
        instance.shared[0].assignment.clone().unwrap()
    }

    impl Machine {
        fn register_with_tests(&self, name: &str) -> PathBuf {
            let path = self.register(name, "postgres:18");
            self.declare_test_database(&path);
            path
        }

        fn declare_test_database(&self, path: &Path) {
            let mut record = self.instance(path);
            record.shared[0].has_test_database = true;
            self.store
                .locked(Duration::from_secs(5), |locked| {
                    locked.apply(&[RegistryChange::SaveInstance(record)])
                })
                .unwrap();
        }

        fn prepare(&self, path: &Path) -> Prepared {
            self.lifecycle(&AllFree)
                .prepare_instance(path)
                .unwrap()
                .unwrap()
        }

        fn databases_of(&self, path: &Path) -> Vec<String> {
            database_in(&assignment_of(&self.instance(path)))
                .databases()
                .map(str::to_owned)
                .collect()
        }
    }

    #[test]
    fn should_create_a_test_database_beside_the_development_one() {
        let machine = Machine::new();
        let path = machine.register_with_tests("app-main");

        let prepared = machine.prepare(&path);

        assert_eq!(
            prepared.instance.shared[0].test_database(),
            Some("app_main_test")
        );
        assert!(machine.docker.has_database("app_main"));
        assert!(machine.docker.has_database("app_main_test"));
    }

    #[test]
    fn should_add_the_test_database_to_a_switched_instance_without_a_first_activation() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        machine.prepare(&path);
        machine.declare_test_database(&path);

        let prepared = machine.prepare(&path);

        assert!(!prepared.is_first_activation);
        assert!(machine.docker.has_database("app_main_test"));
    }

    #[test]
    fn should_not_give_a_test_database_the_name_another_instance_holds() {
        let machine = Machine::new();
        let neighbour = machine.register("app-test", "postgres:18");
        machine.prepare(&neighbour);
        let path = machine.register_with_tests("app");

        machine.prepare(&path);

        let test = machine.databases_of(&path).remove(1);
        assert_ne!(test, "app_test");
        assert!(test.ends_with("_test"));
    }

    #[test]
    fn should_drop_both_databases_of_a_leaving_instance_and_no_other() {
        let machine = Machine::new();
        let leaving = machine.register_with_tests("app-one");
        let staying = machine.register_with_tests("app-two");
        machine.prepare(&leaving);
        machine.prepare(&staying);

        machine
            .lifecycle(&AllFree)
            .release_instance(&machine.instance(&leaving))
            .unwrap();

        assert!(!machine.docker.has_database("app_one"));
        assert!(!machine.docker.has_database("app_one_test"));
        assert!(machine.docker.has_database("app_two"));
        assert!(machine.docker.has_database("app_two_test"));
    }

    #[test]
    fn should_recreate_both_databases_on_reset() {
        let machine = Machine::new();
        let path = machine.register_with_tests("app-main");
        machine.prepare(&path);
        machine.docker.state.borrow_mut().calls.clear();

        let count = machine
            .lifecycle(&AllFree)
            .reset_instance(&machine.instance(&path))
            .unwrap();

        assert_eq!(count, 1);
        assert!(machine.docker.has_database("app_main"));
        assert!(machine.docker.has_database("app_main_test"));
    }

    #[test]
    fn should_not_take_over_a_test_database_devslot_did_not_make() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        machine.prepare(&path);
        machine
            .docker
            .state
            .borrow_mut()
            .databases
            .insert("app_main_test".to_owned(), "someone".to_owned());
        machine.declare_test_database(&path);

        let outcome = machine.lifecycle(&AllFree).prepare_instance(&path);
        machine
            .lifecycle(&AllFree)
            .release_instance(&machine.instance(&path))
            .unwrap();

        assert!(matches!(outcome, Err(SharedError::Refused(_))));
        assert!(!machine.docker.has_database("app_main"));
        assert!(machine.docker.has_database("app_main_test"));
    }

    #[test]
    fn should_create_the_server_and_the_database_on_the_first_activation() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");

        let prepared = machine
            .lifecycle(&AllFree)
            .prepare_instance(&path)
            .unwrap()
            .unwrap();

        let assignment = assignment_of(&prepared.instance);
        assert!(prepared.is_first_activation);
        assert!(assignment.is_created);
        assert!(
            machine
                .docker
                .has_database(&database_in(&assignment).database)
        );
        assert_eq!(machine.store.read().unwrap().shared_servers.len(), 1);
    }

    #[test]
    fn should_not_recreate_anything_when_the_instance_is_prepared_again() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);
        lifecycle.prepare_instance(&path).unwrap();
        let calls_before = machine.docker.calls().len();

        let prepared = lifecycle.prepare_instance(&path).unwrap().unwrap();

        assert!(!prepared.is_first_activation);
        assert_eq!(machine.docker.calls().len(), calls_before);
    }

    #[test]
    fn should_give_two_instances_one_server_and_two_databases() {
        let machine = Machine::new();
        let first = machine.register("app-main", "postgres:18");
        let second = machine.register("app-feature", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);

        lifecycle.prepare_instance(&first).unwrap();
        lifecycle.prepare_instance(&second).unwrap();

        let first_assignment = assignment_of(&machine.instance(&first));
        let second_assignment = assignment_of(&machine.instance(&second));
        assert_eq!(first_assignment.server, second_assignment.server);
        assert_ne!(
            database_in(&first_assignment).database,
            database_in(&second_assignment).database
        );
        assert_eq!(machine.store.read().unwrap().shared_servers.len(), 1);
    }

    #[test]
    fn should_give_one_server_per_image() {
        let machine = Machine::new();
        let first = machine.register("app-main", "postgres:18");
        let second = machine.register("app-feature", "postgres:16");
        let lifecycle = machine.lifecycle(&AllFree);

        lifecycle.prepare_instance(&first).unwrap();
        lifecycle.prepare_instance(&second).unwrap();

        let servers = machine.store.read().unwrap().shared_servers;
        assert_eq!(servers.len(), 2);
        assert_ne!(servers[0].port, servers[1].port);
    }

    #[test]
    fn should_skip_a_busy_port_for_the_server() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        let first_port = SlotGeometry::default().range_of(0).unwrap().first;

        let probe = BusyPorts(vec![first_port]);

        machine.lifecycle(&probe).prepare_instance(&path).unwrap();

        let servers = machine.store.read().unwrap().shared_servers;
        assert_eq!(servers[0].port, first_port + 1);
    }

    #[test]
    fn should_fail_without_a_server_port_when_the_whole_slot_is_busy() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        let busy = SlotGeometry::default()
            .range_of(0)
            .unwrap()
            .ports()
            .collect();

        let probe = BusyPorts(busy);

        let error = machine
            .lifecycle(&probe)
            .prepare_instance(&path)
            .unwrap_err();

        assert!(matches!(error, SharedError::NoServerPort));
        assert_eq!(machine.docker.calls(), Vec::<String>::new());
    }

    #[test]
    fn should_leave_the_database_pending_when_provisioning_fails_and_finish_it_on_retry() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);
        machine.docker.state.borrow_mut().failing_sql = Some("CREATE ROLE".to_owned());

        let failure = lifecycle.prepare_instance(&path);

        assert!(failure.is_err());
        assert!(!assignment_of(&machine.instance(&path)).is_created);
        machine.docker.state.borrow_mut().failing_sql = None;
        let prepared = lifecycle.prepare_instance(&path).unwrap().unwrap();
        assert!(assignment_of(&prepared.instance).is_created);
    }

    #[test]
    fn should_keep_the_server_and_the_neighbour_database_when_one_instance_leaves() {
        let machine = Machine::new();
        let leaving = machine.register("app-main", "postgres:18");
        let staying = machine.register("app-feature", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);
        lifecycle.prepare_instance(&leaving).unwrap();
        lifecycle.prepare_instance(&staying).unwrap();
        let leaving_record = machine.instance(&leaving);
        let staying_assignment = assignment_of(&machine.instance(&staying));

        lifecycle.release_instance(&leaving_record).unwrap();

        assert!(
            !machine
                .docker
                .has_database(&database_in(&assignment_of(&leaving_record)).database)
        );
        assert!(
            machine
                .docker
                .has_database(&database_in(&staying_assignment).database)
        );
        assert!(
            machine
                .docker
                .has_role(&database_in(&staying_assignment).role)
        );
        assert_eq!(machine.store.read().unwrap().shared_servers.len(), 1);
    }

    #[test]
    fn should_remove_the_server_when_its_last_instance_leaves() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);
        lifecycle.prepare_instance(&path).unwrap();
        let record = machine.instance(&path);
        let server_name = assignment_of(&record).server;

        lifecycle.release_instance(&record).unwrap();

        assert_eq!(machine.store.read().unwrap().shared_servers, Vec::new());
        assert!(
            !machine
                .docker
                .state
                .borrow()
                .containers
                .contains_key(&server_name)
        );
    }

    #[test]
    fn should_keep_the_server_when_a_database_that_devslot_did_not_make_is_on_it() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);
        lifecycle.prepare_instance(&path).unwrap();
        machine
            .docker
            .state
            .borrow_mut()
            .databases
            .insert("someone_else".to_owned(), "someone_else".to_owned());
        let record = machine.instance(&path);

        lifecycle.release_instance(&record).unwrap();

        assert!(machine.docker.has_database("someone_else"));
        assert_eq!(machine.store.read().unwrap().shared_servers.len(), 1);
    }

    #[test]
    fn should_recreate_only_the_database_of_the_instance_that_resets() {
        let machine = Machine::new();
        let resetting = machine.register("app-main", "postgres:18");
        let neighbour = machine.register("app-feature", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);
        lifecycle.prepare_instance(&resetting).unwrap();
        lifecycle.prepare_instance(&neighbour).unwrap();
        let neighbour_assignment = assignment_of(&machine.instance(&neighbour));
        machine.docker.state.borrow_mut().calls.clear();

        let count = lifecycle
            .reset_instance(&machine.instance(&resetting))
            .unwrap();

        assert_eq!(count, 1);
        assert!(
            machine
                .docker
                .has_database(&database_in(&neighbour_assignment).database)
        );
        assert!(
            machine
                .docker
                .calls()
                .iter()
                .all(|call| !call.contains(&database_in(&neighbour_assignment).database))
        );
    }

    #[test]
    fn should_reset_every_instance_of_a_server_and_no_other_server() {
        let machine = Machine::new();
        let first = machine.register("app-main", "postgres:18");
        let second = machine.register("app-feature", "postgres:18");
        let other_server = machine.register("app-old", "postgres:16");
        let lifecycle = machine.lifecycle(&AllFree);
        for path in [&first, &second, &other_server] {
            lifecycle.prepare_instance(path).unwrap();
        }
        let server_name = assignment_of(&machine.instance(&first)).server;

        let count = lifecycle.reset_server(&server_name).unwrap();

        assert_eq!(count, ServerReset::Databases(2));
    }

    #[test]
    fn should_release_an_instance_whose_activation_a_foreign_container_refused() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);
        machine
            .docker
            .state
            .borrow_mut()
            .containers
            .insert("devslot-postgres-18".to_owned(), (true, None));
        let failure = lifecycle.prepare_instance(&path);

        lifecycle
            .release_instance(&machine.instance(&path))
            .unwrap();

        assert!(failure.is_err());
        assert_eq!(machine.store.read().unwrap().shared_servers, Vec::new());
        assert!(
            machine
                .docker
                .state
                .borrow()
                .containers
                .contains_key("devslot-postgres-18")
        );
        assert_eq!(machine.docker.calls(), Vec::<String>::new());
    }

    #[test]
    fn should_give_two_services_of_one_instance_their_own_database() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        machine.add_use(&path, "postgres-test", "postgres:18");

        machine.lifecycle(&AllFree).prepare_instance(&path).unwrap();

        let instance = machine.instance(&path);
        let first = instance.shared[0].assignment.clone().unwrap();
        let second = instance.shared[1].assignment.clone().unwrap();
        assert_ne!(database_in(&first).database, database_in(&second).database);
        assert_ne!(database_in(&first).role, database_in(&second).role);
        assert!(machine.docker.has_database(&database_in(&first).database));
        assert!(machine.docker.has_database(&database_in(&second).database));
    }

    #[test]
    fn should_leave_nothing_behind_and_pick_another_port_after_a_failed_creation() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        machine.docker.state.borrow_mut().is_creation_failing = true;
        let failure = machine.lifecycle(&AllFree).prepare_instance(&path);
        let is_container_left = !machine.docker.state.borrow().containers.is_empty();
        let is_volume_left = !machine.docker.state.borrow().volumes.is_empty();
        let servers_left = machine.store.read().unwrap().shared_servers;
        machine.docker.state.borrow_mut().is_creation_failing = false;

        machine
            .lifecycle(&BusyPorts(vec![20000]))
            .prepare_instance(&path)
            .unwrap();

        assert!(failure.is_err());
        assert!(!is_container_left);
        assert!(!is_volume_left);
        assert_eq!(servers_left, Vec::new());
        assert_eq!(assignment_of(&machine.instance(&path)).port, 20001);
    }

    #[test]
    fn should_start_a_stopped_server_of_a_switched_instance() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);
        lifecycle.prepare_instance(&path).unwrap();
        machine
            .docker
            .state
            .borrow_mut()
            .containers
            .get_mut("devslot-postgres-18")
            .unwrap()
            .0 = false;

        lifecycle.ensure_servers(&machine.instance(&path)).unwrap();

        assert!(machine.docker.state.borrow().containers["devslot-postgres-18"].0);
    }

    #[test]
    fn should_make_the_database_again_when_the_server_and_its_data_are_gone() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);
        lifecycle.prepare_instance(&path).unwrap();
        {
            let mut state = machine.docker.state.borrow_mut();
            state.containers.clear();
            state.volumes.clear();
            state.databases.clear();
            state.roles.clear();
        }

        lifecycle.ensure_servers(&machine.instance(&path)).unwrap();

        let database = database_in(&assignment_of(&machine.instance(&path)))
            .database
            .clone();
        assert!(machine.docker.has_database(&database));
    }

    #[test]
    fn should_remove_the_server_when_the_other_user_released_but_is_still_registered() {
        let machine = Machine::new();
        let first = machine.register("app-main", "postgres:18");
        let second = machine.register("app-feat", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);
        lifecycle.prepare_instance(&first).unwrap();
        lifecycle.prepare_instance(&second).unwrap();
        let leaving_first = machine.instance(&first);
        let leaving_second = machine.instance(&second);

        lifecycle.release_instance(&leaving_first).unwrap();
        lifecycle.release_instance(&leaving_second).unwrap();

        assert!(machine.docker.state.borrow().containers.is_empty());
        assert!(machine.docker.state.borrow().volumes.is_empty());
        assert_eq!(machine.store.read().unwrap().shared_servers, Vec::new());
    }

    #[test]
    fn should_not_open_a_shell_in_a_container_that_took_the_server_name() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);
        lifecycle.prepare_instance(&path).unwrap();
        machine
            .docker
            .state
            .borrow_mut()
            .containers
            .insert("devslot-postgres-18".to_owned(), (true, None));

        let shell = lifecycle.open_shell(&machine.instance(&path), None);

        assert!(shell.is_err());
        assert!(
            !machine
                .docker
                .calls()
                .iter()
                .any(|call| call.starts_with("shell"))
        );
    }

    #[test]
    fn should_register_the_server_again_when_it_was_forgotten_before_the_activation() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);
        let (server_record, assignment) = lifecycle.assign(&path).unwrap().unwrap().remove(0);
        machine
            .store
            .locked(Duration::from_secs(5), |locked| {
                locked.apply(&[RegistryChange::RemoveSharedServer(
                    server_record.name.clone(),
                )])
            })
            .unwrap();

        lifecycle
            .activate(&path, &server_record, &assignment)
            .unwrap();

        assert_eq!(
            machine.store.read().unwrap().shared_servers,
            vec![server_record]
        );
    }

    #[test]
    fn should_make_the_database_of_a_neighbour_again_when_the_server_already_runs() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);
        lifecycle.prepare_instance(&path).unwrap();
        machine.docker.state.borrow_mut().databases.clear();

        lifecycle.ensure_servers(&machine.instance(&path)).unwrap();

        let database = database_in(&assignment_of(&machine.instance(&path)))
            .database
            .clone();
        assert!(machine.docker.has_database(&database));
    }

    #[test]
    fn should_take_another_port_when_a_new_server_took_the_one_of_a_forgotten_server() {
        let machine = Machine::new();
        let first = machine.register("app-main", "postgres:18");
        let second = machine.register("app-feat", "postgres:17");
        let lifecycle = machine.lifecycle(&AllFree);
        let (server_record, assignment) = lifecycle.assign(&first).unwrap().unwrap().remove(0);
        machine
            .store
            .locked(Duration::from_secs(5), |locked| {
                locked.apply(&[RegistryChange::RemoveSharedServer(
                    server_record.name.clone(),
                )])
            })
            .unwrap();
        lifecycle.assign(&second).unwrap();

        let port = lifecycle
            .activate(&first, &server_record, &assignment)
            .unwrap()
            .unwrap();

        assert_ne!(port.port, server_record.port);
        assert_eq!(machine.store.read().unwrap().shared_servers.len(), 2);
    }

    #[test]
    fn should_refuse_to_reset_a_server_the_registry_does_not_know() {
        let machine = Machine::new();

        let error = machine
            .lifecycle(&AllFree)
            .reset_server("devslot-postgres-99")
            .unwrap_err();

        assert!(matches!(error, SharedError::Refused(_)));
    }

    fn apply(store: &RegistryStore, change: RegistryChange) {
        store
            .locked(Duration::from_secs(5), |locked| locked.apply(&[change]))
            .unwrap();
    }

    /// Two instances on one server, the first of which has left since its
    /// record was read: the stale record and the server name.
    fn left_instance(machine: &Machine) -> (InstanceRecord, String) {
        let leaving = machine.register("app-main", "postgres:18");
        let staying = machine.register("app-feature", "postgres:18");
        let lifecycle = machine.lifecycle(&AllFree);
        lifecycle.prepare_instance(&leaving).unwrap();
        lifecycle.prepare_instance(&staying).unwrap();
        let stale = machine.instance(&leaving);
        lifecycle.release_instance(&stale).unwrap();
        let server = assignment_of(&stale).server;
        (stale, server)
    }

    #[test]
    fn should_not_bring_back_the_database_when_the_instance_left_before_its_servers_are_ensured() {
        let machine = Machine::new();
        let (stale, _) = left_instance(&machine);

        machine.lifecycle(&AllFree).ensure_servers(&stale).unwrap();

        let database = database_in(&assignment_of(&stale)).database.clone();
        assert!(!machine.docker.has_database(&database));
    }

    #[test]
    fn should_reset_nothing_when_the_instance_left_before_the_reset() {
        let machine = Machine::new();
        let (stale, _) = left_instance(&machine);

        let count = machine.lifecycle(&AllFree).reset_instance(&stale).unwrap();

        assert_eq!(count, 0);
        assert!(
            !machine
                .docker
                .has_database(&database_in(&assignment_of(&stale)).database)
        );
    }

    #[test]
    fn should_not_recreate_a_server_removed_while_its_restart_waited() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        machine.lifecycle(&AllFree).prepare_instance(&path).unwrap();
        let server = assignment_of(&machine.instance(&path)).server;
        machine.docker.state.borrow_mut().containers.clear();
        let removed = RegistryChange::RemoveSharedServer(server.clone());

        let restarted = machine.race(
            &server,
            |store| apply(store, removed),
            |lifecycle| lifecycle.restart_server(&server),
        );

        assert!(matches!(restarted, Err(SharedError::Refused(_))));
        assert!(machine.docker.state.borrow().containers.is_empty());
    }

    #[test]
    fn should_open_no_shell_when_the_server_is_removed_while_it_waited() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        machine.lifecycle(&AllFree).prepare_instance(&path).unwrap();
        let record = machine.instance(&path);
        let server = assignment_of(&record).server;
        machine.docker.state.borrow_mut().containers.clear();
        let removed = RegistryChange::RemoveSharedServer(server.clone());

        let shell = machine.race(
            &server,
            |store| apply(store, removed),
            |lifecycle| lifecycle.open_shell(&record, None),
        );

        assert!(matches!(shell, Err(SharedError::Refused(_))));
        assert!(machine.docker.state.borrow().containers.is_empty());
    }

    #[test]
    fn should_create_nothing_when_the_instance_leaves_while_its_activation_waits() {
        let machine = Machine::new();
        let path = machine.register("app-main", "postgres:18");
        let leaving = path.clone();

        let prepared = machine
            .race(
                "devslot-postgres-18",
                move |store| {
                    while store.read().unwrap().shared_servers.is_empty() {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    apply(store, RegistryChange::RemoveInstance(leaving));
                },
                |lifecycle| lifecycle.prepare_instance(&path),
            )
            .unwrap();

        assert!(prepared.is_none());
        assert!(machine.docker.state.borrow().containers.is_empty());
        assert!(machine.docker.state.borrow().databases.is_empty());
    }

    const MAILPIT_IMAGE: &str = "axllent/mailpit:v1.28";

    fn mailbox_use() -> SharedUse {
        SharedUse {
            service: "mailpit".to_owned(),
            image: MAILPIT_IMAGE.to_owned(),
            family: SharedFamily::Mailpit,
            port_variable: "SMTP_PORT".to_owned(),
            scale_variable: "MAILPIT_SCALE".to_owned(),
            service_variables: crate::shared::model::ServiceVariables::Mailpit {
                web_port: "MAILPIT_UI_PORT".to_owned(),
            },
            is_active: true,
            has_test_database: false,
            assignment: None,
        }
    }

    impl Machine {
        fn register_mailbox(&self, name: &str) -> PathBuf {
            let path = self.register(name, MAILPIT_IMAGE);
            let mut record = self.instance(&path);
            record.shared = vec![mailbox_use()];
            self.store
                .locked(Duration::from_secs(5), |locked| {
                    locked.apply(&[RegistryChange::SaveInstance(record)])
                })
                .unwrap();
            path
        }
    }

    #[test]
    fn should_give_two_instances_one_mailbox_server_on_two_ports() {
        let machine = Machine::new();
        let first = machine.register_mailbox("app-main");
        let second = machine.register_mailbox("app-feature");

        machine.prepare(&first);
        machine.prepare(&second);

        let servers = machine.store.read().unwrap().shared_servers;
        assert_eq!(servers.len(), 1);
        assert_ne!(Some(servers[0].port), servers[0].web_port);
        let creations: Vec<String> = machine
            .docker
            .calls()
            .into_iter()
            .filter(|call| !call.starts_with("start "))
            .collect();
        assert_eq!(
            creations,
            [format!(
                "create {} on {} and {}",
                servers[0].name,
                servers[0].port,
                servers[0].web_port.unwrap()
            )]
        );
        let assignment = assignment_of(&machine.instance(&second));
        assert_eq!(assignment.port, servers[0].port);
        assert_eq!(assignment.web_port(), servers[0].web_port);
    }

    #[test]
    fn should_leave_the_mailbox_alone_when_an_instance_resets() {
        let machine = Machine::new();
        let path = machine.register_mailbox("app-main");
        machine.prepare(&path);
        let calls_before = machine.docker.calls();

        let count = machine
            .lifecycle(&AllFree)
            .reset_instance(&machine.instance(&path))
            .unwrap();

        assert_eq!(count, 0);
        assert_eq!(machine.docker.calls(), calls_before);
    }

    #[test]
    fn should_empty_the_mailbox_when_its_server_is_reset() {
        let machine = Machine::new();
        let path = machine.register_mailbox("app-main");
        machine.prepare(&path);
        let server = assignment_of(&machine.instance(&path)).server;
        let calls_before = machine.docker.calls().len();

        let reset = machine.lifecycle(&AllFree).reset_server(&server).unwrap();

        assert_eq!(reset, ServerReset::Mailbox);
        let calls = machine.docker.calls().split_off(calls_before);
        assert_eq!(calls[0], format!("rm {server}"));
        assert_eq!(calls[1], format!("volume rm {server}-data"));
        assert!(calls[2].starts_with(&format!("create {server} on ")));
    }

    #[test]
    fn should_remove_the_mailbox_server_only_when_its_last_instance_leaves() {
        let machine = Machine::new();
        let first = machine.register_mailbox("app-main");
        let second = machine.register_mailbox("app-feature");
        machine.prepare(&first);
        machine.prepare(&second);
        let server = assignment_of(&machine.instance(&first)).server;
        let lifecycle = machine.lifecycle(&AllFree);

        lifecycle
            .release_instance(&machine.instance(&first))
            .unwrap();
        assert!(
            machine
                .docker
                .state
                .borrow()
                .containers
                .contains_key(&server)
        );

        lifecycle
            .release_instance(&machine.instance(&second))
            .unwrap();
        assert!(
            !machine
                .docker
                .state
                .borrow()
                .containers
                .contains_key(&server)
        );
        assert!(machine.docker.state.borrow().volumes.is_empty());
        assert_eq!(machine.store.read().unwrap().shared_servers, Vec::new());
    }
}
