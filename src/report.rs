//! The result of `ds doctor`.

use serde::Serialize;

use crate::checks::finding::{Finding, Summary};
use crate::discovery::{ManagedPort, PortKind};
use crate::inventory::CheckoutKind;
use crate::project_setup::SetupState;
use crate::services_state::ServicesState;
use crate::tunneler::TunnelerHint;
use crate::worktree_note::TicketLink;

/// The version of the `--json` contract.
pub const REPORT_VERSION: u8 = 1;

/// Everything `ds doctor` found, in the shape `--json` prints.
#[derive(Debug, Serialize)]
pub struct DoctorReport {
    /// The version of this contract.
    pub version: u8,
    /// The checkout root.
    pub checkout: String,
    /// The dev compose file, when there is one.
    pub compose_file: Option<String>,
    /// The managed port variables.
    pub ports: Vec<ManagedPort>,
    /// The problems found.
    pub findings: Vec<Finding>,
    /// The counts by level.
    pub summary: Summary,
}

impl DoctorReport {
    /// Whether at least one finding is an error.
    pub fn has_errors(&self) -> bool {
        self.summary.errors > 0
    }
}

/// One port of a registered instance, in the shape `ds info --json` prints.
/// `ds ls --json` uses the same shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InfoPort {
    /// The variable name.
    #[serde(rename = "var")]
    pub variable: String,
    /// The port the app listens on: the forced one, else the allocated one.
    pub port: u16,
    /// Web or service.
    pub kind: PortKind,
    /// The compose service that publishes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    /// The container port behind it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<u16>,
    /// The port the variable takes when the app runs without devslot, when
    /// known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<u16>,
    /// Where a web port can be opened; absent for a service port.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Whether `devslot.local.toml` forces the port: it then lies outside the
    /// slot range and may be shared with another instance. Absent otherwise.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub forced: bool,
    /// Where the instance runs when this port is the one of a shared server:
    /// `port` is then the port of the server. Absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared: Option<InfoShared>,
}

/// The shared server an instance runs on, and its database there when the
/// server holds databases. The name of the role is never part of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InfoShared {
    /// The name of the server, as `shared[].name` of `ds ls --json`.
    pub server: String,
    /// The database of the instance on that server; absent on a server without
    /// databases.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<String>,
    /// The database its tests run on; absent when the project has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test_database: Option<String>,
}

/// What `ds info` knows about a registered checkout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RegisteredInfo {
    /// The version of this contract.
    pub version: u8,
    /// Always true.
    pub registered: bool,
    /// The instance name, also the compose project name.
    pub name: String,
    /// The raw repository name (the folder name outside git): the same for
    /// every worktree of a repository. `null` when the entry predates it.
    pub project: Option<String>,
    /// The checkout root.
    pub path: String,
    /// Whether git counts the checkout as a linked worktree. `null` when the
    /// entry predates it.
    pub worktree: Option<bool>,
    /// The slot number.
    pub slot: u32,
    /// The local host name of the instance, `<label>.localhost`.
    pub host: String,
    /// Where the app opens: the URL of the web port `[web] port` names, on
    /// the host of the instance; `null` without that setting.
    pub app_url: Option<String>,
    /// The first and last port of the slot.
    pub range: [u16; 2],
    /// The dev compose file, relative to the checkout root.
    pub compose_file: Option<String>,
    /// Where the compose file choice comes from: a config file or detection.
    pub compose_file_origin: Option<String>,
    /// The ports of the instance.
    pub ports: Vec<InfoPort>,
    /// Whether the compose services are up.
    pub services: ServicesState,
    /// What the worktree does, written by `ds describe`; `null` when none was.
    pub description: Option<String>,
    /// The ticket of the work, written by `ds describe`; `null` when none was.
    pub ticket: Option<ListedTicket>,
    /// The command and the link that open the instance from the user's
    /// computer through Tunneler. Absent, not `null`, when `[tunneler] host`
    /// is not configured or invalid, or the name is outside the bounds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tunneler: Option<TunnelerHint>,
}

/// What `ds info` says about a checkout that is not registered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnregisteredInfo {
    /// The version of this contract.
    pub version: u8,
    /// Always false.
    pub registered: bool,
    /// The checkout root.
    pub path: String,
    /// Whether `ds rm` opted the checkout out of automatic registration.
    pub opted_out: bool,
}

/// The answer of `ds info`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum InfoReport {
    /// The checkout is registered.
    Registered(Box<RegisteredInfo>),
    /// The checkout is not registered.
    Unregistered(UnregisteredInfo),
}

/// Whether the server of the web interface runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UiState {
    /// The unit of the server is active.
    Running,
    /// There is no unit, or it ended.
    Stopped,
}

/// The `ui` key of `ds ls --json`: where the web interface is, and whether its
/// server runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UiReport {
    /// `None` (`null`) when systemd could not be asked.
    pub state: Option<UiState>,
    /// The port of the interface.
    pub port: u16,
    /// Its address.
    pub url: String,
}

/// Whether the container of a shared server runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SharedState {
    /// The container runs.
    Running,
    /// The container exists and is stopped.
    Stopped,
    /// There is no container: it was removed by hand.
    Missing,
}

/// The port of a shared server on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SharedPort {
    /// The port on `127.0.0.1`.
    pub port: u16,
    /// The container port behind it.
    pub target: u16,
    /// The address of the web page, on the port that serves one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// A server shared between instances, in `shared` of `ds ls --json`. A client
/// ignores the keys it does not know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SharedService {
    /// The name of the container.
    pub name: String,
    /// The exact image.
    pub image: String,
    /// What the server is: `postgres` or `mailpit`.
    pub family: &'static str,
    /// `null` when Docker could not tell.
    pub state: Option<SharedState>,
    /// What the container uses, from its cgroup; `null` when it does not run
    /// or the figure cannot be read.
    pub memory_bytes: Option<u64>,
    /// The ports the server listens on.
    pub ports: Vec<SharedPort>,
}

/// The verbs and fields this `ds` offers to a client of `ds ls --json`: a
/// client ignores the ones it does not know. `"app"`: the `app` field, and
/// `ds up` starts the app in the background; `"logs"`: `ds logs`; `"restart"`:
/// `ds restart`; `"instance"`: `--instance <name>` of `ds up`, `ds down`,
/// `ds restart` and `ds logs`; `"sessions"`: the `sessions` and
/// `other_listeners` fields; `"ui"`: the `ui` field, and `ds ui`;
/// `"services"`: the `services` field of each instance; `"kept"`: the root
/// `kept_worktrees` key; `"activity"`: the `last_activity` field;
/// `"describe"`: `ds describe`, and the `description` and `ticket` fields;
/// `"folder"`: the `folder` field, and the removal of an instance whose folder
/// is gone;
/// `"shared"`: the filled `shared` array, the `shared` key of the ports that
/// run on a server of it, and `ds psql`; `"projects"`: the root `projects` and
/// `projects_partial` keys.
pub const CAPABILITIES: [&str; 13] = [
    "activity", "app", "describe", "folder", "instance", "kept", "logs", "projects", "restart",
    "services", "sessions", "shared", "ui",
];

/// Whether the folder of an instance is still there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FolderState {
    /// The folder exists, or the system cannot tell.
    Present,
    /// The system says the folder does not exist.
    Missing,
}

/// The ticket of a worktree, in the shape `ds ls --json` and `ds info --json`
/// print: the link and its domain, both from the same URL parse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListedTicket {
    /// The `https://` link, normalized; devslot never opens it.
    pub url: String,
    /// Its domain, in punycode when it is not ASCII: show it next to the link.
    pub host: String,
}

impl From<&TicketLink> for ListedTicket {
    fn from(link: &TicketLink) -> Self {
        Self {
            url: link.url().to_owned(),
            host: link.host().to_owned(),
        }
    }
}

/// Where the app of an instance is, as systemd tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AppState {
    /// The unit runs and, when `[web] port` is set, the app listens on it.
    Running,
    /// The unit is active but the app does not listen on its web port yet.
    Starting,
    /// The unit is going down.
    Stopping,
    /// No unit runs.
    Stopped,
    /// The unit ended on an error and was not reset.
    Failed,
}

impl AppState {
    /// The word `ds ls` prints.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Starting => "starting",
            Self::Stopping => "stopping",
            Self::Stopped => "stopped",
            Self::Failed => "failed",
        }
    }
}

/// How a failed unit ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AppFailure {
    /// The main process exited with a non-zero status.
    ExitCode,
    /// A signal killed it.
    Signal,
    /// The memory ceiling killed it.
    OomKill,
    /// An operation of systemd timed out.
    Timeout,
    /// It dumped core.
    CoreDump,
    /// Any other reason systemd gives.
    Other,
}

/// The app of an instance that has a `run` key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppReport {
    /// Where the app is.
    pub state: AppState,
    /// When the unit last changed state, an RFC 3339 UTC date; `null` when
    /// systemd does not hold the unit (the normal case of a stopped app).
    pub since: Option<String>,
    /// The memory the unit holds; only for `running`, `starting` and `stopping`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_bytes: Option<u64>,
    /// How the unit failed; only for `failed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<AppFailure>,
    /// The exit status of the app; only for `failed` with `exit-code`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_status: Option<i32>,
}

/// The `app` key of an instance: omitted without a `run` key, `null` when
/// systemd could not answer, the report otherwise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum AppField {
    /// The instance has no `run` key: the key is left out.
    Absent,
    /// systemd could not be asked (unreachable, too slow): `null`.
    Unknown,
    /// What systemd says.
    Known(AppReport),
}

impl AppField {
    /// Whether the key is left out.
    pub const fn is_absent(&self) -> bool {
        matches!(self, Self::Absent)
    }

    /// The word `ds ls` prints in the `APP` column.
    pub const fn word(&self) -> &'static str {
        match self {
            Self::Absent => "-",
            Self::Unknown => "unknown",
            Self::Known(report) => report.state.word(),
        }
    }
}

/// A Claude Code session devslot sees in a checkout. A `null` id or title
/// means devslot does not know it, not that there is none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ListedSession {
    /// The session id.
    pub id: Option<String>,
    /// The title the user gave the session (`--name`, `/rename`) as it was
    /// when the session started.
    pub title: Option<String>,
}

/// A process of the user that listens on a port of an instance without being
/// part of its app unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OtherListener {
    /// The port.
    pub port: u16,
    /// The process id.
    pub pid: i32,
    /// The kernel name of the process.
    pub comm: String,
}

/// A compose service of an instance, in the shape `ds ls --json` prints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListedService {
    /// The service name in the compose file; the key that joins `ports[].service`.
    pub name: String,
    /// The image; `null` when unknown (a service with `build:` alone, or an
    /// entry saved before devslot stored it).
    pub image: Option<String>,
    /// Whether the service is built locally.
    pub build: bool,
    /// Whether a container of the service runs; `null` when Docker could not
    /// tell.
    pub running: Option<bool>,
}

/// A worktree that Claude Code asked to remove and that is still there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListedKeptWorktree {
    /// The worktree.
    pub path: String,
    /// The name of the instance registered at that path; `null` when none is.
    pub instance: Option<String>,
    /// Why it was kept, from a closed list of words; a client reads a word it
    /// does not know as `other`.
    pub code: &'static str,
    /// The same reason in a few English words, for display.
    pub reason: String,
    /// The UTC date of the request, `YYYY-MM-DD`.
    pub date: String,
}

/// One instance in the shape `ds ls --json` prints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListedInstance {
    /// The instance name, also the compose project name.
    pub name: String,
    /// The raw repository name, the same for every worktree of a repository;
    /// `null` for an entry saved before devslot stored it.
    pub project: Option<String>,
    /// The checkout root.
    pub path: String,
    /// Whether the folder at `path` is still there.
    pub folder: FolderState,
    /// Whether git counts the checkout as a linked worktree; `null` for an
    /// entry saved before devslot stored it.
    pub worktree: Option<bool>,
    /// The slot number.
    pub slot: u32,
    /// The local host name of the instance, `<label>.localhost`.
    pub host: String,
    /// Where the app opens, as in `ds info --json`; `null` without `[web] port`.
    pub app_url: Option<String>,
    /// Whether a container of the compose project runs; `null` when Docker
    /// could not tell.
    pub services_running: Option<bool>,
    /// The short name of the branch the checkout is on; `null` for a detached
    /// `HEAD`, an unreadable one or a folder outside git.
    pub branch: Option<String>,
    /// The app (the `run` key), as systemd tells; omitted without a `run` key.
    #[serde(skip_serializing_if = "AppField::is_absent")]
    pub app: AppField,
    /// The live Claude Code sessions devslot sees in the checkout, at most 20.
    /// An empty list does not prove the worktree is free: a session started
    /// without hooks is seen only through its process, or not at all.
    pub sessions: Vec<ListedSession>,
    /// The processes of the user that listen on a port of the instance
    /// without belonging to its app unit (`ds run`, a server started by
    /// hand), at most 20.
    pub other_listeners: Vec<OtherListener>,
    /// The ports of the instance.
    pub ports: Vec<InfoPort>,
    /// Every service of the compose file, published or not, except those a
    /// shared server replaces. Omitted for an entry saved before devslot
    /// stored them (refreshed by the next `ds ensure`); `[]` when the compose
    /// file has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub services: Option<Vec<ListedService>>,
    /// When the worktree was last used, an RFC 3339 UTC date read from file
    /// dates (the git index, `logs/HEAD`, the session leases); `null` when no
    /// file is readable.
    pub last_activity: Option<String>,
    /// What the worktree does, written by `ds describe`; `null` when none was.
    pub description: Option<String>,
    /// The ticket of the work, written by `ds describe`; `null` when none was.
    pub ticket: Option<ListedTicket>,
    /// The command and the link that open the instance through Tunneler, as in
    /// `ds info --json`. Omitted, never `null`, without a valid `[tunneler]
    /// host`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tunneler: Option<TunnelerHint>,
}

/// What `ds ls --json` prints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListReport {
    /// The version of this contract.
    pub version: u8,
    /// What this `ds` offers a client; see [`CAPABILITIES`].
    pub capabilities: Vec<&'static str>,
    /// The web interface of this machine.
    pub ui: UiReport,
    /// The servers shared between instances.
    pub shared: Vec<SharedService>,
    /// The worktrees Claude Code asked to remove and that are still there.
    pub kept_worktrees: Vec<ListedKeptWorktree>,
    /// Every instance of the machine.
    pub instances: Vec<ListedInstance>,
    /// Every repository found on the machine, and the folders devslot cannot
    /// give to one. Each instance is in one of them.
    pub projects: Vec<ListedProject>,
    /// Whether some folders were left unread.
    pub projects_partial: bool,
}

/// A project of `ds ls --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListedProject {
    /// The folder name of the repository.
    pub name: String,
    /// The main checkout, or the folder that groups its remains.
    pub path: String,
    /// `ready`, `to_configure`, or `null` when it shows no app.
    pub state: Option<SetupState>,
    /// Whether another project has the same name.
    pub is_ambiguous: bool,
    /// The last `ds worktree land` of the repository or of one of its clones.
    pub last_landing: Option<ListedLanding>,
    /// Its folders, the main checkout only when it is an instance.
    pub checkouts: Vec<ListedCheckout>,
}

/// A folder of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListedCheckout {
    /// A digest of the path, stable while the folder stays there.
    pub id: String,
    /// `worktree`, `clone`, `leftover` or `broken_link`.
    pub kind: CheckoutKind,
    /// Where it is.
    pub path: String,
    /// The branch it is on; `null` when git does not say.
    pub branch: Option<String>,
    /// The instance registered for it.
    pub instance: Option<String>,
    /// For a broken link: whether `git worktree repair` may be proposed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_repairable: Option<bool>,
    /// The worktree whose record a repair would take, when that is why not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_owner: Option<String>,
    /// For a leftover: whether it lies in the worktrees root and holds no
    /// file, so that the web interface may offer to delete it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_empty: Option<bool>,
}

/// The last landing of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListedLanding {
    /// The UTC date, `YYYY-MM-DD`.
    pub date: String,
    /// The branch that was landed.
    pub branch: String,
    /// The base it was landed on.
    pub target: String,
    /// The `base=` word of the `land:` line.
    pub base: String,
    /// The `remote-branch=` word of the `land:` line.
    pub remote_branch: String,
}
