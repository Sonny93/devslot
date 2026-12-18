//! The Docker calls a shared server needs, behind a trait so the lifecycle is
//! tested against an in-memory fake. Nothing here keeps the output of a call
//! that could quote a password: stderr is dropped, SQL goes through stdin.

use std::ffi::OsString;
use std::io::{IsTerminal, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use super::error::SharedError;
use super::model::SharedFamily;
use super::secrets::Login;
use crate::docker::docker_program;
use crate::process::{kill_process_group, next_poll_delay, spawn_with_retry};

/// The label that holds the identity of the registry that made a server.
pub const IDENTITY_LABEL: &str = "devslot.shared";
/// The label that holds the instance count marker: always `server`.
pub const KIND_LABEL: &str = "devslot.kind";

const FAST_TIMEOUT: Duration = Duration::from_secs(15);
const SLOW_TIMEOUT: Duration = Duration::from_secs(110);
const SQL_TIMEOUT: Duration = Duration::from_secs(30);
const PASSWORD_VARIABLE: &str = "PGPASSWORD";
const SERVER_PASSWORD_VARIABLE: &str = "POSTGRES_PASSWORD";
const SERVER_USER_VARIABLE: &str = "POSTGRES_USER";
const SERVER_DATABASE_VARIABLE: &str = "POSTGRES_DB";
/// Without it the image makes a database named after the superuser, and the
/// server would never count as empty.
const SERVER_DATABASE: &str = "postgres";
/// Mailpit keeps its inbox in a temporary file deleted when it stops unless it
/// is told where to; any SMTP login is accepted, whatever a project sends.
const MAILBOX_SETTINGS: [&str; 3] = [
    "MP_DATABASE=/data/mailpit.db",
    "MP_SMTP_AUTH_ACCEPT_ANY=1",
    "MP_SMTP_AUTH_ALLOW_INSECURE=1",
];
const INITDB_ARGUMENTS: &str =
    "POSTGRES_INITDB_ARGS=--auth-local=scram-sha-256 --auth-host=scram-sha-256";

/// What Docker says about a container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainerStatus {
    /// There is no such container.
    Missing,
    /// It exists and is stopped.
    Stopped {
        /// The identity label, when it carries one.
        identity: Option<String>,
    },
    /// It is running.
    Running {
        /// The identity label, when it carries one.
        identity: Option<String>,
    },
}

impl ContainerStatus {
    /// Whether the container exists.
    pub const fn exists(&self) -> bool {
        !matches!(self, Self::Missing)
    }

    /// The identity label of an existing container.
    pub fn identity(&self) -> Option<&str> {
        match self {
            Self::Missing => None,
            Self::Stopped { identity } | Self::Running { identity } => identity.as_deref(),
        }
    }
}

/// What a new server container is made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerSpec {
    /// The container name.
    pub name: String,
    /// The exact image.
    pub image: String,
    /// What the server is.
    pub family: SharedFamily,
    /// Each port on 127.0.0.1 with the container port behind it.
    pub ports: Vec<(u16, u16)>,
    /// The volume name.
    pub volume: String,
    /// The folder of the image that holds the data.
    pub volume_path: String,
    /// The identity of the registry.
    pub identity: String,
}

/// Where a SQL script runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlTarget<'a> {
    /// The container.
    pub server: &'a str,
    /// The role that connects.
    pub login: &'a Login,
    /// The database it connects to.
    pub database: &'a str,
}

/// How to ask a server whether it is ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness<'a> {
    /// `pg_isready`, as the superuser.
    Postgres(&'a Login),
    /// The health command of mailpit.
    Mailpit,
}

/// The Docker calls of a shared server.
pub trait SharedDocker {
    /// The state of the container `name`.
    fn status(&self, name: &str) -> Result<ContainerStatus, SharedError>;
    /// The folder of `image` that holds its data, pulling the image when needed.
    fn volume_path(&self, image: &str) -> Result<String, SharedError>;
    /// Creates and starts the container, with `superuser` as its first role on
    /// a server that has roles.
    fn create(&self, spec: &ServerSpec, superuser: Option<&Login>) -> Result<(), SharedError>;
    /// Starts a stopped container.
    fn start(&self, name: &str) -> Result<(), SharedError>;
    /// Restarts the container.
    fn restart(&self, name: &str) -> Result<(), SharedError>;
    /// Whether the server accepts connections.
    fn is_ready(&self, name: &str, readiness: Readiness<'_>) -> bool;
    /// Runs `sql` read from stdin and returns what it printed, unaligned and
    /// without headers.
    fn run_sql(&self, target: &SqlTarget<'_>, sql: &str) -> Result<String, SharedError>;
    /// Opens `psql` on the terminal of the user.
    fn open_shell(&self, target: &SqlTarget<'_>, image: &str) -> Result<u8, SharedError>;
    /// Removes the container and its anonymous volumes.
    fn remove_container(&self, name: &str) -> Result<(), SharedError>;
    /// The identity label of the volume `name`: `None` when there is no such
    /// volume, `Some(None)` when it has no label.
    fn volume_identity(&self, name: &str) -> Result<Option<Option<String>>, SharedError>;
    /// Creates the named volume with the identity label.
    fn create_volume(&self, name: &str, identity: &str) -> Result<(), SharedError>;
    /// Removes the named volume.
    fn remove_volume(&self, name: &str) -> Result<(), SharedError>;
}

/// The real `docker`, from `$DEVSLOT_DOCKER` or the path.
#[derive(Debug, Clone)]
pub struct DockerCli {
    program: OsString,
}

struct Call<'a> {
    step: &'static str,
    arguments: Vec<String>,
    variables: Vec<(&'a str, &'a str)>,
    input: Option<&'a str>,
    timeout: Duration,
}

struct Finished {
    is_success: bool,
    stdout: String,
}

impl DockerCli {
    /// Uses `$DEVSLOT_DOCKER`, else `docker`.
    pub fn from_environment() -> Self {
        Self {
            program: docker_program(),
        }
    }

    fn program_name(&self) -> String {
        self.program.to_string_lossy().into_owned()
    }

    fn command(&self, call: &Call<'_>) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&call.arguments);
        for (name, value) in &call.variables {
            command.env(name, value);
        }
        command.process_group(0);
        command
    }

    fn run(&self, call: &Call<'_>) -> Result<Finished, SharedError> {
        let mut command = self.command(call);
        command
            .stdin(if call.input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child =
            spawn_with_retry(&mut command).map_err(|error| SharedError::Unavailable {
                program: self.program_name(),
                reason: error.kind().to_string(),
            })?;
        let writer = call.input.map(|text| {
            let mut stdin = child.stdin.take();
            let bytes = text.as_bytes().to_vec();
            thread::spawn(move || {
                if let Some(stream) = stdin.as_mut() {
                    let _ = stream.write_all(&bytes);
                }
            })
        });
        let mut stdout = child.stdout.take();
        let reader = thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(stream) = stdout.as_mut() {
                let _ = stream.read_to_end(&mut bytes);
            }
            String::from_utf8_lossy(&bytes).into_owned()
        });
        let status = wait_for(&mut child, call)?;
        if let Some(writer) = writer {
            let _ = writer.join();
        }
        Ok(Finished {
            is_success: status,
            stdout: reader.join().unwrap_or_default(),
        })
    }

    fn run_checked(&self, call: &Call<'_>) -> Result<String, SharedError> {
        let finished = self.run(call)?;
        if finished.is_success {
            return Ok(finished.stdout);
        }
        Err(SharedError::Failed { step: call.step })
    }

    fn simple(step: &'static str, arguments: &[&str], timeout: Duration) -> Call<'static> {
        Call {
            step,
            arguments: arguments
                .iter()
                .map(|argument| (*argument).to_owned())
                .collect(),
            variables: Vec::new(),
            input: None,
            timeout,
        }
    }
}

fn wait_for(child: &mut std::process::Child, call: &Call<'_>) -> Result<bool, SharedError> {
    let started = Instant::now();
    let mut delay = None;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.success()),
            Ok(None) if started.elapsed() < call.timeout => {
                let next = next_poll_delay(delay);
                thread::sleep(next);
                delay = Some(next);
            }
            Ok(None) => {
                kill_process_group(child);
                let _ = child.wait();
                return Err(SharedError::TimedOut {
                    step: call.step,
                    seconds: call.timeout.as_secs(),
                });
            }
            Err(_) => return Err(SharedError::Failed { step: call.step }),
        }
    }
}

const VOLUME_FORMAT: &str = "{{index .Labels \"devslot.shared\"}}";
const STATUS_FORMAT: &str = "{{.State.Running}} {{index .Config.Labels \"devslot.shared\"}}";

fn parse_status(text: &str) -> ContainerStatus {
    let mut words = text.split_whitespace();
    let is_running = words.next() == Some("true");
    let identity = words
        .next()
        .filter(|word| *word != "<no" && !word.is_empty())
        .map(str::to_owned);
    if is_running {
        ContainerStatus::Running { identity }
    } else {
        ContainerStatus::Stopped { identity }
    }
}

fn first_volume_path(text: &str) -> Option<String> {
    let start = text.find('"')? + 1;
    let length = text[start..].find('"')?;
    let path = &text[start..start + length];
    path.starts_with('/').then(|| path.to_owned())
}

impl DockerCli {
    /// A failed `inspect` only means "not there" when the daemon answers.
    fn confirm_daemon(&self) -> Result<(), SharedError> {
        self.run_checked(&Self::simple(
            "version",
            &["version", "--format", "{{.Server.Version}}"],
            FAST_TIMEOUT,
        ))
        .map(|_| ())
    }
}

impl SharedDocker for DockerCli {
    fn status(&self, name: &str) -> Result<ContainerStatus, SharedError> {
        let call = Self::simple(
            "inspect",
            &["inspect", "--format", STATUS_FORMAT, name],
            FAST_TIMEOUT,
        );
        let finished = self.run(&call)?;
        if !finished.is_success {
            self.confirm_daemon()?;
            return Ok(ContainerStatus::Missing);
        }
        Ok(parse_status(&finished.stdout))
    }

    fn volume_path(&self, image: &str) -> Result<String, SharedError> {
        let inspect = |step| {
            Self::simple(
                step,
                &[
                    "image",
                    "inspect",
                    "--format",
                    "{{json .Config.Volumes}}",
                    image,
                ],
                FAST_TIMEOUT,
            )
        };
        let mut finished = self.run(&inspect("image inspect"))?;
        if !finished.is_success {
            self.run_checked(&Self::simple(
                "pull",
                &["pull", "--quiet", image],
                SLOW_TIMEOUT,
            ))?;
            finished = self.run(&inspect("image inspect"))?;
        }
        first_volume_path(&finished.stdout)
            .filter(|_| finished.is_success)
            .ok_or(SharedError::Failed {
                step: "image inspect",
            })
    }

    fn create(&self, spec: &ServerSpec, superuser: Option<&Login>) -> Result<(), SharedError> {
        let environment = superuser.map_or_default(server_environment);
        let call = Call {
            step: "run",
            arguments: creation_arguments(spec, &environment),
            variables: environment,
            input: None,
            timeout: SLOW_TIMEOUT,
        };
        self.run_checked(&call).map(|_| ())
    }

    fn start(&self, name: &str) -> Result<(), SharedError> {
        self.run_checked(&Self::simple("start", &["start", name], FAST_TIMEOUT))
            .map(|_| ())
    }

    fn restart(&self, name: &str) -> Result<(), SharedError> {
        self.run_checked(&Self::simple("restart", &["restart", name], SLOW_TIMEOUT))
            .map(|_| ())
    }

    fn is_ready(&self, name: &str, readiness: Readiness<'_>) -> bool {
        let call = Self::simple(
            "readiness",
            &readiness_arguments(name, readiness),
            FAST_TIMEOUT,
        );
        self.run(&call).is_ok_and(|finished| finished.is_success)
    }

    fn run_sql(&self, target: &SqlTarget<'_>, sql: &str) -> Result<String, SharedError> {
        let call = Call {
            step: "exec psql",
            arguments: script_arguments(target),
            variables: vec![(PASSWORD_VARIABLE, target.login.password.as_str())],
            input: Some(&admin_script(sql)),
            timeout: SQL_TIMEOUT,
        };
        self.run_checked(&call)
    }

    fn open_shell(&self, target: &SqlTarget<'_>, image: &str) -> Result<u8, SharedError> {
        let mut command = Command::new(&self.program);
        command
            .args(shell_arguments(
                target,
                image,
                std::io::stdin().is_terminal(),
            ))
            .env(PASSWORD_VARIABLE, &target.login.password)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
        let status = spawn_with_retry(&mut command)
            .and_then(|mut child| child.wait())
            .map_err(|error| SharedError::Unavailable {
                program: self.program_name(),
                reason: error.kind().to_string(),
            })?;
        Ok(status
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .unwrap_or(1))
    }

    fn remove_container(&self, name: &str) -> Result<(), SharedError> {
        self.run_checked(&Self::simple("rm", &["rm", "-f", "-v", name], SLOW_TIMEOUT))
            .map(|_| ())
    }

    fn volume_identity(&self, name: &str) -> Result<Option<Option<String>>, SharedError> {
        let call = Self::simple(
            "volume inspect",
            &["volume", "inspect", "--format", VOLUME_FORMAT, name],
            FAST_TIMEOUT,
        );
        let finished = self.run(&call)?;
        if !finished.is_success {
            self.confirm_daemon()?;
            return Ok(None);
        }
        Ok(Some(
            finished
                .stdout
                .split_whitespace()
                .next()
                .filter(|word| *word != "<no")
                .map(str::to_owned),
        ))
    }

    fn create_volume(&self, name: &str, identity: &str) -> Result<(), SharedError> {
        let label = format!("{IDENTITY_LABEL}={identity}");
        self.run_checked(&Self::simple(
            "volume create",
            &["volume", "create", "--label", &label, name],
            FAST_TIMEOUT,
        ))
        .map(|_| ())
    }

    fn remove_volume(&self, name: &str) -> Result<(), SharedError> {
        self.run_checked(&Self::simple(
            "volume rm",
            &["volume", "rm", name],
            FAST_TIMEOUT,
        ))
        .map(|_| ())
    }
}

fn creation_arguments(spec: &ServerSpec, environment: &[(&str, &str)]) -> Vec<String> {
    let mut arguments = [
        "run",
        "-d",
        "--name",
        &spec.name,
        "--restart",
        "unless-stopped",
    ]
    .map(str::to_owned)
    .to_vec();
    for (host_port, container_port) in &spec.ports {
        arguments.extend([
            "-p".to_owned(),
            format!("127.0.0.1:{host_port}:{container_port}"),
        ]);
    }
    arguments.extend([
        "-v".to_owned(),
        format!("{}:{}", spec.volume, spec.volume_path),
        "--label".to_owned(),
        format!("{IDENTITY_LABEL}={}", spec.identity),
        "--label".to_owned(),
        format!("{KIND_LABEL}=server"),
    ]);
    let settings: &[&str] = match spec.family {
        SharedFamily::Postgres => &[INITDB_ARGUMENTS],
        SharedFamily::Mailpit => &MAILBOX_SETTINGS,
    };
    for setting in settings {
        arguments.extend(["-e".to_owned(), (*setting).to_owned()]);
    }
    arguments.extend(passed_by_name(environment));
    arguments.push(spec.image.clone());
    arguments
}

fn readiness_arguments<'a>(name: &'a str, readiness: Readiness<'a>) -> Vec<&'a str> {
    match readiness {
        Readiness::Postgres(superuser) => vec![
            "exec",
            name,
            "pg_isready",
            "-q",
            "-h",
            "127.0.0.1",
            "-U",
            &superuser.user,
            "-d",
            "postgres",
        ],
        Readiness::Mailpit => vec!["exec", name, "/mailpit", "readyz"],
    }
}

/// What the image reads at its first start. The values reach it through the
/// environment of the `docker` process, never its arguments.
pub(crate) fn server_environment(superuser: &Login) -> Vec<(&'static str, &str)> {
    vec![
        (SERVER_USER_VARIABLE, superuser.user.as_str()),
        (SERVER_PASSWORD_VARIABLE, superuser.password.as_str()),
        (SERVER_DATABASE_VARIABLE, SERVER_DATABASE),
    ]
}

fn passed_by_name(environment: &[(&str, &str)]) -> impl Iterator<Item = String> {
    environment
        .iter()
        .flat_map(|(name, _)| ["-e".to_owned(), (*name).to_owned()])
}

fn connection_arguments(target: &SqlTarget<'_>) -> Vec<String> {
    ["-X", "-q", "-U", &target.login.user, "-d", target.database]
        .map(str::to_owned)
        .to_vec()
}

/// psql runs in a throwaway container that only shares the network of the
/// server: `\!` in the server container would be a root shell there, with the
/// superuser password and the data of every instance.
fn shell_arguments(target: &SqlTarget<'_>, image: &str, is_terminal: bool) -> Vec<String> {
    let mut arguments = vec![
        "run".to_owned(),
        "--rm".to_owned(),
        if is_terminal { "-it" } else { "-i" }.to_owned(),
        "--network".to_owned(),
        format!("container:{}", target.server),
        "--label".to_owned(),
        format!("{KIND_LABEL}=client"),
        "-e".to_owned(),
        PASSWORD_VARIABLE.to_owned(),
        "--entrypoint".to_owned(),
        "psql".to_owned(),
        image.to_owned(),
    ];
    arguments.extend(connection_arguments(target));
    arguments.extend(["-h".to_owned(), "127.0.0.1".to_owned()]);
    arguments
}

/// Every script runs as the superuser: nothing a role created may be found
/// before the system catalog.
fn admin_script(sql: &str) -> String {
    format!("SET search_path = pg_catalog, pg_temp;\n{sql}")
}

fn script_arguments(target: &SqlTarget<'_>) -> Vec<String> {
    let mut arguments = ["exec", "-i", "-e", PASSWORD_VARIABLE, target.server, "psql"]
        .map(str::to_owned)
        .to_vec();
    arguments.extend(connection_arguments(target));
    arguments.extend([
        "-v".to_owned(),
        "ON_ERROR_STOP=1".to_owned(),
        "-A".to_owned(),
        "-t".to_owned(),
        "-f".to_owned(),
        "-".to_owned(),
    ]);
    arguments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_read_the_running_state_and_identity_of_a_container() {
        assert_eq!(
            parse_status("true abc123\n"),
            ContainerStatus::Running {
                identity: Some("abc123".to_owned())
            }
        );
        assert_eq!(
            parse_status("false <no value>\n"),
            ContainerStatus::Stopped { identity: None }
        );
    }

    #[test]
    fn should_pass_the_password_by_name_and_the_sql_by_stdin_when_running_a_script() {
        let login = Login {
            user: "dsadmin_1".to_owned(),
            password: "topsecret".to_owned(),
        };
        let target = SqlTarget {
            server: "devslot-postgres-18",
            login: &login,
            database: "postgres",
        };

        let arguments = script_arguments(&target);

        assert!(
            !arguments
                .iter()
                .any(|argument| argument.contains("topsecret"))
        );
        assert!(
            arguments
                .windows(2)
                .any(|pair| pair == ["-e", "PGPASSWORD"])
        );
        assert_eq!(arguments.last().map(String::as_str), Some("-"));
    }

    #[test]
    fn should_publish_both_mailbox_ports_on_the_loopback_and_keep_the_mails_in_the_volume() {
        let spec = ServerSpec {
            name: "devslot-mailpit-v1-28".to_owned(),
            image: "axllent/mailpit:v1.28".to_owned(),
            family: SharedFamily::Mailpit,
            ports: vec![(20001, 1025), (20002, 8025)],
            volume: "devslot-mailpit-v1-28-data".to_owned(),
            volume_path: "/data".to_owned(),
            identity: "abc".to_owned(),
        };

        let arguments = creation_arguments(&spec, &[]);

        let line = arguments.join(" ");
        assert!(line.contains("-p 127.0.0.1:20001:1025 -p 127.0.0.1:20002:8025"));
        assert!(line.contains("-v devslot-mailpit-v1-28-data:/data"));
        assert!(line.contains("-e MP_DATABASE=/data/mailpit.db"));
        assert!(line.ends_with("axllent/mailpit:v1.28"));
    }

    #[test]
    fn should_read_the_first_volume_path_of_an_image() {
        assert_eq!(
            first_volume_path("{\"/var/lib/postgresql\":{}}\n"),
            Some("/var/lib/postgresql".to_owned())
        );
        assert_eq!(first_volume_path("null\n"), None);
    }

    #[test]
    fn should_not_report_a_missing_container_when_the_daemon_does_not_answer() {
        let docker = DockerCli {
            program: OsString::from("false"),
        };

        let status = docker.status("devslot-postgres-18");

        assert!(matches!(
            status,
            Err(SharedError::Failed { step: "version" })
        ));
    }

    #[test]
    fn should_open_the_shell_outside_the_server_container_without_the_password_in_it() {
        let login = Login {
            user: "ds_app".to_owned(),
            password: "topsecret".to_owned(),
        };
        let target = SqlTarget {
            server: "devslot-postgres-18",
            login: &login,
            database: "app",
        };

        let arguments = shell_arguments(&target, "postgres:18", true);

        assert_eq!(arguments[0], "run");
        assert!(arguments.contains(&"container:devslot-postgres-18".to_owned()));
        assert!(
            !arguments
                .iter()
                .any(|argument| argument.contains("topsecret"))
        );
    }

    #[test]
    fn should_search_only_the_system_catalog_when_running_as_the_superuser() {
        let script = admin_script("SELECT 1;\n");

        assert_eq!(
            script,
            "SET search_path = pg_catalog, pg_temp;\nSELECT 1;\n"
        );
    }
}
