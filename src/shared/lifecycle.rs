//! What the commands that start, reset and remove an instance do on the shared
//! servers. The registry lock is only held to read and write the registry,
//! never while Docker pulls an image or a server starts: a lock file per
//! server serializes the work on one server.

use std::path::Path;
use std::time::Duration;

use crate::allocation::PortProbe;
use crate::global_config::SlotGeometry;
use crate::paths::DevslotPaths;
use crate::registry::lock::RegistryLock;
use crate::registry::record::{InstanceRecord, Registry, RegistryChange};
use crate::registry::store::RegistryStore;

use super::docker::{SharedDocker, SqlTarget};
use super::error::SharedError;
use super::model::{SharedAssignment, SharedServerRecord, SharedUse};
use super::names;
use super::secrets::{Login, SecretStore};
use super::server::{self, ServerContext};

const REGISTRY_LOCK_TIMEOUT: Duration = Duration::from_secs(5);
const SERVER_LOCK_TIMEOUT: Duration = Duration::from_secs(120);
const SERVER_PORT_SLOT: u32 = 0;
const SERVER_ENDPOINT_PORT: u16 = 5432;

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
        let lock_file = self
            .state_directory()
            .join(format!("shared-{server_name}.lock"));
        let _lock = RegistryLock::acquire(&lock_file, SERVER_LOCK_TIMEOUT)?;
        let secrets = SecretStore::in_state(self.state_directory());
        let identity = self.identity();
        action(&ServerContext {
            docker: self.docker,
            secrets: &secrets,
            identity: &identity,
            ready_timeout: self.ready_timeout,
        })
    }

    /// Makes sure every active shared use of the instance at `path` has a
    /// running server and a database, and records it. `None` when the registry
    /// does not know the path.
    pub fn prepare_instance(&self, path: &Path) -> Result<Option<Prepared>, SharedError> {
        let Some(pending) = self.assign(path)? else {
            return Ok(None);
        };
        for (server_record, assignment) in &pending {
            self.with_server(&server_record.name, |context| {
                server::ensure_running(context, server_record)?;
                server::provision(context, server_record, assignment)
            })?;
        }
        let is_first_activation = !pending.is_empty();
        let instance = self.mark_created(path, &pending)?;
        Ok(instance.map(|instance| Prepared {
            instance,
            is_first_activation,
        }))
    }

    fn assign(&self, path: &Path) -> Result<Option<Pending>, SharedError> {
        self.store.locked(REGISTRY_LOCK_TIMEOUT, |locked| {
            let Some(instance) = locked.registry().find(path).cloned() else {
                return Ok(None);
            };
            let mut pending = Vec::new();
            let mut uses = instance.shared.clone();
            for shared in uses.iter_mut().filter(|shared| shared.is_active) {
                if shared.is_switched() {
                    continue;
                }
                let (server_record, assignment) =
                    self.choose(locked.registry(), &instance, shared)?;
                locked.apply(&[RegistryChange::SaveSharedServer(server_record.clone())])?;
                shared.assignment = Some(assignment.clone());
                pending.push((server_record, assignment));
            }
            let updated = InstanceRecord {
                shared: uses,
                ..instance
            };
            locked.apply(&[RegistryChange::SaveInstance(updated)])?;
            Ok(Some(pending))
        })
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
        let assignment =
            known.unwrap_or_else(|| new_assignment(registry, instance, &server_record));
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
            return Ok(existing.clone());
        }
        Ok(SharedServerRecord {
            volume: names::volume_name(&name),
            port: self.free_server_port(registry)?,
            target: SERVER_ENDPOINT_PORT,
            image: shared.image.clone(),
            family: shared.family,
            name,
        })
    }

    fn free_server_port(&self, registry: &Registry) -> Result<u16, SharedError> {
        let range = self
            .slots
            .range_of(SERVER_PORT_SLOT)
            .ok_or(SharedError::NoServerPort)?;
        let taken: Vec<u16> = registry
            .shared_servers
            .iter()
            .map(|server| server.port)
            .chain(registry.held_ports())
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
        let registry = self.store.read()?;
        let mut count = 0;
        for assignment in switched_assignments(instance) {
            let Some(server_record) = registry.shared_server(&assignment.server).cloned() else {
                continue;
            };
            self.with_server(&server_record.name, |context| {
                server::ensure_running(context, &server_record)?;
                server::recreate_database(context, &server_record, &assignment)
            })?;
            count += 1;
        }
        Ok(count)
    }

    /// Restarts the container of the server called `name`, creating or
    /// starting it first when it is not there.
    pub fn restart_server(&self, name: &str) -> Result<(), SharedError> {
        let server_record = self.known_server(name)?;
        self.with_server(name, |context| {
            server::ensure_running(context, &server_record)?;
            context.docker.restart(name)?;
            server::ensure_running(context, &server_record).map(|_| ())
        })
    }

    /// Recreates the empty database of every instance that uses the server
    /// called `name`; the count of databases recreated.
    pub fn reset_server(&self, name: &str) -> Result<usize, SharedError> {
        self.known_server(name)?;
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
        Ok(count)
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
            .filter(|shared| shared.is_switched())
            .filter(|shared| service.is_none_or(|name| shared.service == name));
        let (Some(shared), None) = (switched.next(), switched.next()) else {
            return Err(SharedError::Refused(
                "name the service: this instance has no database on a shared server, or several"
                    .to_owned(),
            ));
        };
        let Some(assignment) = shared.assignment.as_ref() else {
            return Err(SharedError::Refused("no database was created".to_owned()));
        };
        let secrets = SecretStore::in_state(self.state_directory());
        let password = secrets.role_password(&assignment.role)?.ok_or_else(|| {
            SharedError::Refused("the password of this database is missing; run ds up".to_owned())
        })?;
        let login = Login {
            user: assignment.role.clone(),
            password,
        };
        self.docker.open_shell(&SqlTarget {
            server: &assignment.server,
            login: &login,
            database: &assignment.database,
        })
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
        let assignments: Vec<SharedAssignment> = instance
            .shared
            .iter()
            .filter_map(|shared| shared.assignment.clone())
            .collect();
        for assignment in &assignments {
            let Some(server_record) = registry.shared_server(&assignment.server).cloned() else {
                continue;
            };
            self.with_server(&server_record.name, |context| {
                server::drop_assignment(context, &server_record, assignment)?;
                context.secrets.forget_role_password(&assignment.role)
            })?;
        }
        for assignment in &assignments {
            self.remove_server_when_unused(&assignment.server, &instance.path)?;
        }
        Ok(())
    }

    fn remove_server_when_unused(&self, name: &str, leaving: &Path) -> Result<(), SharedError> {
        let registry = self.store.read()?;
        let Some(server_record) = registry.shared_server(name).cloned() else {
            return Ok(());
        };
        if is_used_by_other(&registry, name, leaving) {
            return Ok(());
        }
        let is_removed = self.with_server(name, |context| {
            if !context.docker.status(name)?.exists() {
                return Ok(true);
            }
            if !server::is_empty(context, &server_record)? {
                return Ok(false);
            }
            server::remove(context, &server_record)?;
            Ok(true)
        })?;
        if is_removed {
            self.forget_server(name, leaving)?;
        }
        Ok(())
    }

    fn forget_server(&self, name: &str, leaving: &Path) -> Result<(), SharedError> {
        self.store.locked(REGISTRY_LOCK_TIMEOUT, |locked| {
            if is_used_by_other(locked.registry(), name, leaving) {
                return Ok(());
            }
            locked.apply(&[RegistryChange::RemoveSharedServer(name.to_owned())])?;
            Ok(())
        })
    }
}

fn is_used_by_other(registry: &Registry, server_name: &str, leaving: &Path) -> bool {
    registry
        .users_of_server(server_name)
        .any(|user| user.path != leaving)
}

fn switched_assignments(instance: &InstanceRecord) -> Vec<SharedAssignment> {
    instance
        .shared
        .iter()
        .filter(|shared| shared.is_switched())
        .filter_map(|shared| shared.assignment.clone())
        .collect()
}

fn new_assignment(
    registry: &Registry,
    instance: &InstanceRecord,
    server_record: &SharedServerRecord,
) -> SharedAssignment {
    let path = instance.path.display().to_string();
    let taken: Vec<&str> = registry
        .instances
        .iter()
        .filter(|other| other.path != instance.path)
        .flat_map(|other| other.shared.iter())
        .filter_map(|shared| shared.assignment.as_ref())
        .filter(|assignment| assignment.server == server_record.name)
        .flat_map(|assignment| [assignment.database.as_str(), assignment.role.as_str()])
        .collect();
    SharedAssignment {
        server: server_record.name.clone(),
        port: server_record.port,
        database: unique(names::database_name(&instance.name), &path, &taken),
        role: unique(names::role_name(&instance.name), &path, &taken),
        is_created: false,
    }
}

fn unique(candidate: String, path: &str, taken: &[&str]) -> String {
    if taken.contains(&candidate.as_str()) {
        return names::with_hash(&candidate, path);
    }
    candidate
}

fn mark_if_pending(shared: SharedUse, pending: &Pending) -> SharedUse {
    let Some(assignment) = shared.assignment.clone() else {
        return shared;
    };
    let is_pending = pending.iter().any(|(_, done)| {
        done.server == assignment.server
            && done.database == assignment.database
            && done.role == assignment.role
    });
    if !is_pending {
        return shared;
    }
    SharedUse {
        assignment: Some(SharedAssignment {
            is_created: true,
            ..assignment
        }),
        ..shared
    }
}
