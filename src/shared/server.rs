//! Making a shared server run, and the database and role of an instance on it
//! when the server holds databases.
//! Every function here is called under the lock of the server, never under the
//! lock of the registry.

use std::thread;
use std::time::{Duration, Instant};

use super::docker::{ContainerStatus, Readiness, ServerSpec, SharedDocker, SqlTarget};
use super::error::SharedError;
use super::model::{
    DatabaseAccess, SharedAssignment, SharedFamily, SharedServerRecord, is_valid_identifier,
};
use super::secrets::{Login, SecretStore};

const ADMIN_DATABASE: &str = "postgres";
const TEMPLATE_DATABASE: &str = "template1";
const HARDEN_ADMIN_SCRIPT: &str = "REVOKE CREATE ON SCHEMA public FROM PUBLIC;\nREVOKE CONNECT ON DATABASE postgres FROM PUBLIC;\nREVOKE CONNECT ON DATABASE template1 FROM PUBLIC;\n";
const HARDEN_TEMPLATE_SCRIPT: &str = "REVOKE CREATE ON SCHEMA public FROM PUBLIC;\n";
const READY_POLL: Duration = Duration::from_millis(500);
const MARKER_PREFIX: &str = "devslot:";
/// The mailpit image declares no volume: devslot picks the folder of its inbox.
const MAILBOX_VOLUME_PATH: &str = "/data";

/// What the operations on a server need.
pub struct ServerContext<'a> {
    /// The Docker calls.
    pub docker: &'a dyn SharedDocker,
    /// The passwords.
    pub secrets: &'a SecretStore,
    /// The identity of this registry.
    pub identity: &'a str,
    /// How long a server may take to accept connections.
    pub ready_timeout: Duration,
}

/// The state of a role and a database on a server, as the probe reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Probe {
    has_role: bool,
    role_marker: String,
    has_database: bool,
    database_owner: String,
}

fn marker(identity: &str) -> String {
    format!("{MARKER_PREFIX}{identity}")
}

fn quote_literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

fn quote_identifier(name: &str) -> Result<String, SharedError> {
    if is_valid_identifier(name) {
        return Ok(format!("\"{name}\""));
    }
    Err(SharedError::Refused(format!(
        "{name:?} is not a name devslot gives to a database or a role"
    )))
}

fn probe_sql(assignment: &DatabaseAccess) -> Result<String, SharedError> {
    let role = quote_literal(&assignment.role);
    let database = quote_literal(&assignment.database);
    quote_identifier(&assignment.role)?;
    quote_identifier(&assignment.database)?;
    Ok(format!(
        "SELECT (SELECT count(*) FROM pg_roles WHERE rolname = {role}) || '|' || \
         coalesce((SELECT shobj_description(oid, 'pg_authid') FROM pg_roles WHERE rolname = {role}), '') || '|' || \
         (SELECT count(*) FROM pg_database WHERE datname = {database}) || '|' || \
         coalesce((SELECT pg_get_userbyid(datdba) FROM pg_database WHERE datname = {database}), '');\n"
    ))
}

fn parse_probe(text: &str) -> Result<Probe, SharedError> {
    let line = text.lines().next().unwrap_or_default();
    let mut fields = line.split('|');
    let (Some(roles), Some(role_marker), Some(databases), Some(owner)) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return Err(SharedError::Failed { step: "probe" });
    };
    Ok(Probe {
        has_role: roles.trim() == "1",
        role_marker: role_marker.to_owned(),
        has_database: databases.trim() == "1",
        database_owner: owner.trim().to_owned(),
    })
}

fn admin_target<'a>(server: &'a SharedServerRecord, login: &'a Login) -> SqlTarget<'a> {
    SqlTarget {
        server: &server.name,
        login,
        database: ADMIN_DATABASE,
    }
}

fn superuser_of(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
) -> Result<Login, SharedError> {
    ctx.secrets.superuser(&server.name)?.ok_or_else(|| {
        SharedError::Refused(format!(
            "the password of the shared server {} is missing; ds shared reset {} makes it again",
            server.name, server.name
        ))
    })
}

fn probe(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
    login: &Login,
    assignment: &DatabaseAccess,
) -> Result<Probe, SharedError> {
    let sql = probe_sql(assignment)?;
    parse_probe(&ctx.docker.run_sql(&admin_target(server, login), &sql)?)
}

fn wait_until_ready(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
    readiness: Readiness<'_>,
) -> Result<(), SharedError> {
    let started = Instant::now();
    loop {
        if ctx.docker.is_ready(&server.name, readiness) {
            return Ok(());
        }
        if started.elapsed() >= ctx.ready_timeout {
            return Err(SharedError::NotReady {
                server: server.name.clone(),
            });
        }
        thread::sleep(READY_POLL);
    }
}

fn refuse_foreign(
    server: &SharedServerRecord,
    status: &ContainerStatus,
    identity: &str,
) -> Result<(), SharedError> {
    if status.identity() == Some(identity) {
        return Ok(());
    }
    Err(SharedError::Refused(format!(
        "a container called {} exists and devslot did not make it for this registry; remove or rename it, devslot never touches it",
        server.name
    )))
}

/// Whether a container called like `server` exists that this registry did not
/// make.
pub fn is_foreign(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
) -> Result<bool, SharedError> {
    let status = ctx.docker.status(&server.name)?;
    Ok(status.exists() && status.identity() != Some(ctx.identity))
}

/// Whether neither the container nor a volume of this registry is left.
pub fn is_gone(ctx: &ServerContext<'_>, server: &SharedServerRecord) -> Result<bool, SharedError> {
    if ctx.docker.status(&server.name)?.exists() {
        return Ok(false);
    }
    Ok(ctx.docker.volume_identity(&server.volume)? != Some(Some(ctx.identity.to_owned())))
}

/// Makes the server of `server` run and accept connections: creates it when it
/// is missing, starts it when it is stopped. A container of the same name that
/// this registry did not make is refused.
pub fn ensure_running(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
) -> Result<(), SharedError> {
    let status = ctx.docker.status(&server.name)?;
    match status {
        ContainerStatus::Missing => create_server(ctx, server)?,
        ContainerStatus::Stopped { .. } => {
            refuse_foreign(server, &status, ctx.identity)?;
            ctx.docker.start(&server.name)?;
        }
        ContainerStatus::Running { .. } => refuse_foreign(server, &status, ctx.identity)?,
    }
    match server.family {
        SharedFamily::Postgres => {
            let login = superuser_of(ctx, server)?;
            wait_until_ready(ctx, server, Readiness::Postgres(&login))
        }
        SharedFamily::Mailpit => wait_until_ready(ctx, server, Readiness::Mailpit),
    }
}

/// Whether the volume was created by this call.
fn prepare_volume(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
) -> Result<bool, SharedError> {
    match ctx.docker.volume_identity(&server.volume)? {
        None => ctx
            .docker
            .create_volume(&server.volume, ctx.identity)
            .map(|()| true),
        Some(Some(identity)) if identity == ctx.identity => Ok(false),
        Some(_) => Err(SharedError::Refused(format!(
            "a volume called {} exists and devslot did not make it for this registry; remove or rename it, devslot never touches it",
            server.volume
        ))),
    }
}

fn create_server(ctx: &ServerContext<'_>, server: &SharedServerRecord) -> Result<(), SharedError> {
    let volume_path = match server.family {
        SharedFamily::Postgres => ctx.docker.volume_path(&server.image)?,
        SharedFamily::Mailpit => MAILBOX_VOLUME_PATH.to_owned(),
    };
    let is_new_volume = prepare_volume(ctx, server)?;
    let superuser = match server.family {
        SharedFamily::Postgres => Some(ctx.secrets.ensure_superuser(&server.name)?),
        SharedFamily::Mailpit => None,
    };
    let spec = ServerSpec {
        name: server.name.clone(),
        image: server.image.clone(),
        family: server.family,
        ports: published_ports(server),
        volume: server.volume.clone(),
        volume_path,
        identity: ctx.identity.to_owned(),
    };
    ctx.docker
        .create(&spec, superuser.as_ref())
        .inspect_err(|_| discard_failed_creation(ctx, server, is_new_volume))
}

fn published_ports(server: &SharedServerRecord) -> Vec<(u16, u16)> {
    let web = server.web_port.zip(server.family.web_container_port());
    std::iter::once((server.port, server.family.container_port()))
        .chain(web)
        .collect()
}

/// `docker run` leaves a container that never started when its port is taken.
/// Kept, it would fail every later start. Best effort: the failure of the
/// creation is the one to report.
fn discard_failed_creation(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
    is_new_volume: bool,
) {
    let is_ours = |status: &ContainerStatus| status.identity() == Some(ctx.identity);
    if let Ok(status @ ContainerStatus::Stopped { .. }) = ctx.docker.status(&server.name)
        && is_ours(&status)
    {
        let _ = ctx.docker.remove_container(&server.name);
    }
    if is_new_volume {
        let _ = ctx.docker.remove_volume(&server.volume);
    }
}

/// Postgres 14 and older let any role connect to `postgres` and `template1`
/// and create objects there: the superuser would run them, and every new
/// database would copy them. Done before any role exists.
fn harden(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
    login: &Login,
) -> Result<(), SharedError> {
    ctx.docker
        .run_sql(&admin_target(server, login), HARDEN_ADMIN_SCRIPT)?;
    let template = SqlTarget {
        database: TEMPLATE_DATABASE,
        ..admin_target(server, login)
    };
    ctx.docker.run_sql(&template, HARDEN_TEMPLATE_SCRIPT)?;
    Ok(())
}

fn role_script(
    assignment: &DatabaseAccess,
    password: &str,
    identity: &str,
    has_role: bool,
) -> Result<String, SharedError> {
    let role = quote_identifier(&assignment.role)?;
    let password = quote_literal(password);
    if has_role {
        return Ok(format!("ALTER ROLE {role} PASSWORD {password};\n"));
    }
    let comment = quote_literal(&marker(identity));
    Ok(format!(
        "BEGIN;\nCREATE ROLE {role} LOGIN NOSUPERUSER NOCREATEROLE NOCREATEDB PASSWORD {password};\nCOMMENT ON ROLE {role} IS {comment};\nCOMMIT;\n"
    ))
}

fn create_database_script(assignment: &DatabaseAccess) -> Result<String, SharedError> {
    let role = quote_identifier(&assignment.role)?;
    let database = quote_identifier(&assignment.database)?;
    let revoke = revoke_script(assignment)?;
    Ok(format!(
        "CREATE DATABASE {database} OWNER {role};\n{revoke}"
    ))
}

fn revoke_script(assignment: &DatabaseAccess) -> Result<String, SharedError> {
    let database = quote_identifier(&assignment.database)?;
    Ok(format!(
        "REVOKE CONNECT ON DATABASE {database} FROM PUBLIC;\n"
    ))
}

fn drop_database_script(assignment: &DatabaseAccess) -> Result<String, SharedError> {
    let database = quote_identifier(&assignment.database)?;
    Ok(format!(
        "DROP DATABASE IF EXISTS {database} WITH (FORCE);\n"
    ))
}

fn drop_role_script(assignment: &DatabaseAccess) -> Result<String, SharedError> {
    let role = quote_identifier(&assignment.role)?;
    Ok(format!("DROP ROLE IF EXISTS {role};\n"))
}

fn refuse_taken_over(server: &SharedServerRecord, assignment: &DatabaseAccess) -> SharedError {
    SharedError::Refused(format!(
        "the role or the database {} already exists on {} and devslot did not make it; devslot never takes it over",
        assignment.database, server.name
    ))
}

fn check_role_is_ours(
    server: &SharedServerRecord,
    assignment: &DatabaseAccess,
    found: &Probe,
    identity: &str,
) -> Result<(), SharedError> {
    if found.has_role && found.role_marker != marker(identity) {
        return Err(refuse_taken_over(server, assignment));
    }
    if found.has_database && (!found.has_role || found.database_owner != assignment.role) {
        return Err(refuse_taken_over(server, assignment));
    }
    Ok(())
}

/// The state of each database of `assignment`, refused as a whole when the
/// role or one of them is not ours.
fn probe_databases(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
    login: &Login,
    assignment: &DatabaseAccess,
) -> Result<Vec<(DatabaseAccess, Probe)>, SharedError> {
    std::iter::once(assignment.clone())
        .chain(assignment.of_test_database())
        .map(|database| {
            let found = probe(ctx, server, login, &database)?;
            Ok((database, found))
        })
        .collect()
}

fn check_all_are_ours(
    server: &SharedServerRecord,
    databases: &[(DatabaseAccess, Probe)],
    identity: &str,
) -> Result<(), SharedError> {
    databases
        .iter()
        .try_for_each(|(database, found)| check_role_is_ours(server, database, found, identity))
}

/// Whether the role and the databases of `assignment` all exist; nothing is
/// missing on a server without databases.
pub fn is_provisioned(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
    assignment: &SharedAssignment,
) -> Result<bool, SharedError> {
    let Some(assignment) = assignment.database_access() else {
        return Ok(true);
    };
    let login = superuser_of(ctx, server)?;
    Ok(probe_databases(ctx, server, &login, assignment)?
        .iter()
        .all(|(_, found)| found.has_role && found.has_database))
}

/// Creates the role and the databases of `assignment` when they are missing,
/// and applies the password of the role. A role or a database that exists and
/// is not marked as made by this registry is refused, never taken over.
pub fn provision(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
    assignment: &SharedAssignment,
) -> Result<(), SharedError> {
    let Some(assignment) = assignment.database_access() else {
        return Ok(());
    };
    provision_database(ctx, server, assignment)
}

fn provision_database(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
    assignment: &DatabaseAccess,
) -> Result<(), SharedError> {
    let login = superuser_of(ctx, server)?;
    harden(ctx, server, &login)?;
    let databases = probe_databases(ctx, server, &login, assignment)?;
    check_all_are_ours(server, &databases, ctx.identity)?;
    let password = ctx.secrets.ensure_role_password(&assignment.role)?;
    let target = admin_target(server, &login);
    let has_role = databases.iter().any(|(_, found)| found.has_role);
    ctx.docker.run_sql(
        &target,
        &role_script(assignment, &password, ctx.identity, has_role)?,
    )?;
    for (database, found) in &databases {
        let script = if found.has_database {
            revoke_script(database)?
        } else {
            create_database_script(database)?
        };
        ctx.docker.run_sql(&target, &script)?;
    }
    Ok(())
}

/// Drops the databases and recreates them empty, for `ds reset`.
pub fn recreate_database(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
    assignment: &SharedAssignment,
) -> Result<(), SharedError> {
    let Some(assignment) = assignment.database_access() else {
        return Ok(());
    };
    let login = superuser_of(ctx, server)?;
    let databases = probe_databases(ctx, server, &login, assignment)?;
    check_all_are_ours(server, &databases, ctx.identity)?;
    if databases.iter().any(|(_, found)| !found.has_role) {
        return provision_database(ctx, server, assignment);
    }
    let target = admin_target(server, &login);
    for (database, _) in &databases {
        ctx.docker
            .run_sql(&target, &drop_database_script(database)?)?;
        ctx.docker
            .run_sql(&target, &create_database_script(database)?)?;
    }
    Ok(())
}

/// Drops the databases and the role of `assignment`, only when they are the
/// ones this registry made. A server that is not there, or holds no database,
/// has nothing to drop.
pub fn drop_assignment(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
    assignment: &SharedAssignment,
) -> Result<(), SharedError> {
    let is_created = assignment.is_created;
    let Some(assignment) = assignment.database_access() else {
        return Ok(());
    };
    if is_gone(ctx, server)? {
        return Ok(());
    }
    let is_running = matches!(
        ctx.docker.status(&server.name)?,
        ContainerStatus::Running { .. }
    );
    if !is_created && (!is_running || is_foreign(ctx, server)?) {
        return Ok(());
    }
    ensure_running(ctx, server)?;
    let login = superuser_of(ctx, server)?;
    let mut databases = probe_databases(ctx, server, &login, assignment)?;
    databases.retain(|(database, found)| {
        database.database == assignment.database
            || assignment.created_test_database() == Some(database.database.as_str())
            || check_role_is_ours(server, database, found, ctx.identity).is_ok()
    });
    if databases
        .iter()
        .all(|(_, found)| !found.has_role && !found.has_database)
    {
        return Ok(());
    }
    check_all_are_ours(server, &databases, ctx.identity)?;
    let target = admin_target(server, &login);
    for (database, _) in &databases {
        ctx.docker
            .run_sql(&target, &drop_database_script(database)?)?;
    }
    ctx.docker
        .run_sql(&target, &drop_role_script(assignment)?)?;
    Ok(())
}

/// Whether the server holds no database besides the system ones, so removing
/// it loses nothing. A mailpit inbox only holds mails caught in development:
/// it never keeps a server nobody uses.
pub fn is_empty(ctx: &ServerContext<'_>, server: &SharedServerRecord) -> Result<bool, SharedError> {
    if server.family == SharedFamily::Mailpit {
        return Ok(true);
    }
    ensure_running(ctx, server)?;
    let login = superuser_of(ctx, server)?;
    let output = ctx.docker.run_sql(
        &admin_target(server, &login),
        "SELECT count(*) FROM pg_database WHERE NOT datistemplate AND datname <> 'postgres';\n",
    )?;
    Ok(output.trim() == "0")
}

/// Empties the inbox of a mailpit server: it is removed and made again.
pub fn empty_mailbox(
    ctx: &ServerContext<'_>,
    server: &SharedServerRecord,
) -> Result<(), SharedError> {
    remove(ctx, server)?;
    ensure_running(ctx, server)
}

/// Removes the container and the volume of a server this registry made.
pub fn remove(ctx: &ServerContext<'_>, server: &SharedServerRecord) -> Result<(), SharedError> {
    let status = ctx.docker.status(&server.name)?;
    if status.exists() {
        refuse_foreign(server, &status, ctx.identity)?;
        ctx.docker.remove_container(&server.name)?;
    }
    if ctx.docker.volume_identity(&server.volume)? == Some(Some(ctx.identity.to_owned())) {
        ctx.docker.remove_volume(&server.volume)?;
    }
    ctx.secrets.forget_superuser(&server.name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::fake::FakeDocker;
    use crate::shared::model::{Access, SharedFamily};

    const IDENTITY: &str = "abc123";

    fn server() -> SharedServerRecord {
        SharedServerRecord {
            name: "devslot-postgres-18".to_owned(),
            image: "postgres:18".to_owned(),
            family: SharedFamily::Postgres,
            port: 20001,
            target: 5432,
            web_port: None,
            volume: "devslot-postgres-18-data".to_owned(),
        }
    }

    fn assignment(name: &str) -> SharedAssignment {
        SharedAssignment {
            server: "devslot-postgres-18".to_owned(),
            port: 20001,
            is_created: false,
            access: Access::Database(DatabaseAccess {
                database: name.to_owned(),
                role: format!("ds_{name}"),
                test: None,
            }),
        }
    }

    struct Fixture {
        docker: FakeDocker,
        secrets: SecretStore,
        _directory: tempfile::TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            let directory = tempfile::tempdir().unwrap();
            Self {
                docker: FakeDocker::new(),
                secrets: SecretStore::in_state(directory.path()),
                _directory: directory,
            }
        }

        fn context(&self) -> ServerContext<'_> {
            ServerContext {
                docker: &self.docker,
                secrets: &self.secrets,
                identity: IDENTITY,
                ready_timeout: Duration::from_millis(50),
            }
        }
    }

    #[test]
    fn should_create_the_volume_and_the_container_when_the_server_is_missing() {
        let fixture = Fixture::new();

        ensure_running(&fixture.context(), &server()).unwrap();

        let state = fixture.docker.state.borrow();
        assert_eq!(
            state.volumes["devslot-postgres-18-data"].as_deref(),
            Some(IDENTITY)
        );
        assert_eq!(
            state.containers["devslot-postgres-18"],
            (true, Some(IDENTITY.to_owned()))
        );
    }

    #[test]
    fn should_only_start_the_container_when_the_server_is_stopped() {
        let fixture = Fixture::new();
        fixture
            .secrets
            .ensure_superuser("devslot-postgres-18")
            .unwrap();
        fixture.docker.state.borrow_mut().containers.insert(
            "devslot-postgres-18".to_owned(),
            (false, Some(IDENTITY.to_owned())),
        );

        ensure_running(&fixture.context(), &server()).unwrap();

        assert_eq!(fixture.docker.calls(), ["start devslot-postgres-18"]);
    }

    #[test]
    fn should_refuse_a_container_of_the_same_name_that_this_registry_did_not_make() {
        let fixture = Fixture::new();
        fixture
            .docker
            .state
            .borrow_mut()
            .containers
            .insert("devslot-postgres-18".to_owned(), (true, None));

        let error = ensure_running(&fixture.context(), &server()).unwrap_err();

        assert!(matches!(error, SharedError::Refused(_)));
        assert_eq!(fixture.docker.calls(), Vec::<String>::new());
    }

    #[test]
    fn should_refuse_a_volume_of_the_same_name_that_this_registry_did_not_make() {
        let fixture = Fixture::new();
        fixture
            .docker
            .state
            .borrow_mut()
            .volumes
            .insert("devslot-postgres-18-data".to_owned(), None);

        let error = ensure_running(&fixture.context(), &server()).unwrap_err();

        assert!(matches!(error, SharedError::Refused(_)));
        assert!(fixture.docker.state.borrow().containers.is_empty());
    }

    #[test]
    fn should_fail_when_the_server_never_accepts_connections() {
        let fixture = Fixture::new();
        fixture.docker.state.borrow_mut().is_ready = false;

        let error = ensure_running(&fixture.context(), &server()).unwrap_err();

        assert!(matches!(error, SharedError::NotReady { .. }));
    }

    #[test]
    fn should_create_the_role_and_the_database_once() {
        let fixture = Fixture::new();
        let context = fixture.context();
        ensure_running(&context, &server()).unwrap();

        provision(&context, &server(), &assignment("app_a")).unwrap();
        provision(&context, &server(), &assignment("app_a")).unwrap();

        assert!(fixture.docker.has_database("app_a"));
        assert!(fixture.docker.has_role("ds_app_a"));
        let password = fixture.secrets.role_password("ds_app_a").unwrap().unwrap();
        assert_eq!(fixture.docker.state.borrow().roles["ds_app_a"].1, password);
    }

    #[test]
    fn should_refuse_a_database_that_exists_without_being_made_by_devslot() {
        let fixture = Fixture::new();
        let context = fixture.context();
        ensure_running(&context, &server()).unwrap();
        fixture
            .docker
            .state
            .borrow_mut()
            .databases
            .insert("app_a".to_owned(), "someone".to_owned());

        let error = provision(&context, &server(), &assignment("app_a")).unwrap_err();

        assert!(matches!(error, SharedError::Refused(_)));
        assert!(!fixture.docker.has_role("ds_app_a"));
    }

    #[test]
    fn should_refuse_a_role_that_exists_with_another_marker() {
        let fixture = Fixture::new();
        let context = fixture.context();
        ensure_running(&context, &server()).unwrap();
        fixture.docker.state.borrow_mut().roles.insert(
            "ds_app_a".to_owned(),
            ("devslot:other".to_owned(), "x".to_owned()),
        );

        let error = provision(&context, &server(), &assignment("app_a")).unwrap_err();

        assert!(matches!(error, SharedError::Refused(_)));
    }

    #[test]
    fn should_drop_only_the_database_and_the_role_of_the_given_assignment() {
        let fixture = Fixture::new();
        let context = fixture.context();
        ensure_running(&context, &server()).unwrap();
        provision(&context, &server(), &assignment("app_a")).unwrap();
        provision(&context, &server(), &assignment("app_b")).unwrap();

        drop_assignment(&context, &server(), &assignment("app_a")).unwrap();

        assert!(!fixture.docker.has_database("app_a"));
        assert!(!fixture.docker.has_role("ds_app_a"));
        assert!(fixture.docker.has_database("app_b"));
        assert!(fixture.docker.has_role("ds_app_b"));
    }

    #[test]
    fn should_not_drop_a_database_that_devslot_did_not_make() {
        let fixture = Fixture::new();
        let context = fixture.context();
        ensure_running(&context, &server()).unwrap();
        fixture
            .docker
            .state
            .borrow_mut()
            .databases
            .insert("app_a".to_owned(), "someone".to_owned());

        let error = drop_assignment(&context, &server(), &assignment("app_a")).unwrap_err();

        assert!(matches!(error, SharedError::Refused(_)));
        assert!(fixture.docker.has_database("app_a"));
    }

    #[test]
    fn should_empty_the_database_but_keep_the_role_and_its_neighbour_when_resetting() {
        let fixture = Fixture::new();
        let context = fixture.context();
        ensure_running(&context, &server()).unwrap();
        provision(&context, &server(), &assignment("app_a")).unwrap();
        provision(&context, &server(), &assignment("app_b")).unwrap();
        let password = fixture.docker.state.borrow().roles["ds_app_a"].1.clone();

        recreate_database(&context, &server(), &assignment("app_a")).unwrap();

        assert!(fixture.docker.has_database("app_a"));
        assert_eq!(fixture.docker.state.borrow().roles["ds_app_a"].1, password);
        assert!(fixture.docker.has_database("app_b"));
    }

    #[test]
    fn should_say_the_server_is_not_empty_while_a_database_remains() {
        let fixture = Fixture::new();
        let context = fixture.context();
        ensure_running(&context, &server()).unwrap();
        provision(&context, &server(), &assignment("app_a")).unwrap();

        assert!(!is_empty(&context, &server()).unwrap());

        drop_assignment(&context, &server(), &assignment("app_a")).unwrap();
        assert!(is_empty(&context, &server()).unwrap());
    }

    #[test]
    fn should_not_remove_a_volume_that_this_registry_did_not_make() {
        let fixture = Fixture::new();
        fixture
            .docker
            .state
            .borrow_mut()
            .volumes
            .insert("devslot-postgres-18-data".to_owned(), None);

        remove(&fixture.context(), &server()).unwrap();

        assert!(
            fixture
                .docker
                .state
                .borrow()
                .volumes
                .contains_key("devslot-postgres-18-data")
        );
    }

    #[test]
    fn should_remove_the_container_and_the_volume_of_a_server_this_registry_made() {
        let fixture = Fixture::new();
        let context = fixture.context();
        ensure_running(&context, &server()).unwrap();

        remove(&context, &server()).unwrap();

        let state = fixture.docker.state.borrow();
        assert!(state.containers.is_empty());
        assert!(state.volumes.is_empty());
    }
}
