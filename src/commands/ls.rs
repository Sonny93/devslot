//! `ds ls`: every instance of the machine, from the registry, with whether
//! its services run, where its app is, its branch and its sessions. One Docker
//! call, one `systemctl` call and one pass over `/proc` for the whole machine,
//! no `git` or `claude` call. It writes only to forget the gone instances that
//! hold nothing (see `gone_forget`). The files read per instance are small
//! and bounded: its `devslot.local.toml`, its `devslot.toml`, its `HEAD`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::SystemTime;

use crate::app_status::{AppProbe, statuses};
use crate::app_unit::belongs_to_unit;
use crate::app_unit::{ActiveState, SystemdUserManager, UnitDetails, UnitManager, unit_name};
use crate::branch::current_branch;
use crate::cli::args::LsArguments;
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::cli::render::{render_kept_worktrees, render_list_text};
use crate::commands::cleanup;
use crate::commands::gone_forget::forget_empty_gone_instances;
use crate::commands::gone_instance::is_gone;
use crate::commands::info::info_port;
use crate::commands::ls_projects::list_projects;
use crate::commands::machine::Machine;
use crate::commands::shared_step::is_switched_service;
use crate::compose::runner::{
    ComposeRunner, ContainerListing, DockerRunner, ListedContainer, RunningServices,
};
use crate::effective_port::{
    EffectivePort, app_url, effective_ports, is_app_port, read_forcing_settings,
};
use crate::error::ToolError;
use crate::global_config::{GlobalConfig, home_from_environment};
use crate::instance_processes::SystemProcesses;
use crate::instance_processes::{ListenerProcess, Survey, is_session_alive, survey_machine};
use crate::instance_sessions::sessions_of;
use crate::kept_worktrees::{self, KeptWorktree};
use crate::paths::DevslotPaths;
use crate::project_config::{EnvSetting, ProjectConfig};
use crate::registry::record::{InstanceRecord, Registry};
use crate::report::{
    AppField, CAPABILITIES, FolderState, ListReport, ListedInstance, ListedKeptWorktree,
    ListedProject, ListedService, ListedSession, ListedTicket, OtherListener, REPORT_VERSION,
    SharedPort, SharedService, SharedState, UiReport, UiState,
};
use crate::session_leases::{self, SessionLease};
use crate::session_records::{self, SessionRecord, is_hidden_character};
use crate::shared::model::SharedServerRecord;
use crate::tunneler::{TunnelerHost, TunnelerSetting, tunneler_hint};
use crate::ui_setting::DEFAULT_UI_PORT;
use crate::ui_unit;
use crate::worktree_activity::{last_activity, rfc_3339};
use crate::worktree_lock::WorktreeKey;

/// The most listeners listed for one instance.
const MAX_OTHER_LISTENERS: usize = 20;

/// Where the web interface of the machine is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiEndpoint {
    /// The unit of its server.
    pub unit: String,
    /// The port it listens on.
    pub port: u16,
}

/// What `ds ls` reads about an instance outside the registry.
pub trait InstanceProbe {
    /// The unit and the port of the web interface.
    fn ui_endpoint(&self) -> UiEndpoint;
    /// Whether the folder of the checkout of `instance` is still there.
    fn folder(&self, _instance: &InstanceRecord) -> FolderState {
        FolderState::Present
    }
    /// The settings that may force the ports of `instance`.
    fn settings(&self, instance: &InstanceRecord) -> Vec<EnvSetting>;
    /// Whether the checkout of `instance` has a `run` key.
    fn has_run_key(&self, instance: &InstanceRecord) -> bool;
    /// The branch the checkout of `instance` is on.
    fn branch(&self, instance: &InstanceRecord) -> Option<String>;
    /// The live session leases of the checkout of `instance`.
    fn leases(&self, instance: &InstanceRecord) -> Vec<SessionLease>;
    /// The live records the `SessionStart` hook wrote.
    fn records(&self) -> Vec<SessionRecord>;
    /// When the checkout of `instance` was last used, from file dates.
    fn last_activity(&self, instance: &InstanceRecord) -> Option<SystemTime>;
    /// The worktrees Claude Code asked to remove that are still there.
    fn kept_worktrees(&self) -> Vec<KeptWorktree>;
    /// The `[tunneler] host` of the global configuration, when it is valid.
    fn tunneler_host(&self) -> Option<TunnelerHost>;
    /// The projects of the machine, and whether that list is partial.
    fn projects(&self, _registry: &Registry) -> (Vec<ListedProject>, bool) {
        (Vec::new(), false)
    }
    /// Whether the container of `server` runs, and the memory it uses.
    fn shared_state(&self, _server: &SharedServerRecord) -> (Option<SharedState>, Option<u64>) {
        (None, None)
    }
}

struct SystemProbe {
    state_directory: PathBuf,
    ui_endpoint: UiEndpoint,
    kept: Vec<KeptWorktree>,
    tunneler_host: Option<TunnelerHost>,
    containers: Option<BTreeMap<String, ListedContainer>>,
    worktrees_root: Option<PathBuf>,
}

impl InstanceProbe for SystemProbe {
    fn projects(&self, registry: &Registry) -> (Vec<ListedProject>, bool) {
        list_projects(
            registry,
            self.worktrees_root.as_deref(),
            &self.state_directory,
        )
    }

    fn ui_endpoint(&self) -> UiEndpoint {
        self.ui_endpoint.clone()
    }

    fn folder(&self, instance: &InstanceRecord) -> FolderState {
        if is_gone(&instance.path) {
            FolderState::Missing
        } else {
            FolderState::Present
        }
    }

    fn settings(&self, instance: &InstanceRecord) -> Vec<EnvSetting> {
        read_forcing_settings(instance)
    }

    fn has_run_key(&self, instance: &InstanceRecord) -> bool {
        ProjectConfig::load(&instance.path).is_ok_and(|config| config.run.is_some())
    }

    fn branch(&self, instance: &InstanceRecord) -> Option<String> {
        current_branch(&instance.path)
    }

    fn leases(&self, instance: &InstanceRecord) -> Vec<SessionLease> {
        let Some(key) = WorktreeKey::of(&instance.path) else {
            return Vec::new();
        };
        session_leases::live(&self.state_directory, &key, &is_session_alive)
    }

    fn records(&self) -> Vec<SessionRecord> {
        session_records::live(&self.state_directory, &is_session_alive)
    }

    fn last_activity(&self, instance: &InstanceRecord) -> Option<SystemTime> {
        last_activity(&instance.path, &self.state_directory)
    }

    fn kept_worktrees(&self) -> Vec<KeptWorktree> {
        self.kept.clone()
    }

    fn tunneler_host(&self) -> Option<TunnelerHost> {
        self.tunneler_host.clone()
    }

    fn shared_state(&self, server: &SharedServerRecord) -> (Option<SharedState>, Option<u64>) {
        let Some(containers) = &self.containers else {
            return (None, None);
        };
        match containers.get(&server.name) {
            Some(container) if container.is_running => (
                Some(SharedState::Running),
                memory_of_container(&container.id),
            ),
            Some(_) => (Some(SharedState::Stopped), None),
            None => (Some(SharedState::Missing), None),
        }
    }
}

const MEMORY_FILE_CANDIDATES: [&str; 2] = [
    "/sys/fs/cgroup/system.slice/docker-{id}.scope/memory.current",
    "/sys/fs/cgroup/docker/{id}/memory.current",
];

fn memory_of_container(id: &str) -> Option<u64> {
    if id.is_empty() || !id.chars().all(|character| character.is_ascii_hexdigit()) {
        return None;
    }
    MEMORY_FILE_CANDIDATES.iter().find_map(|template| {
        let text = std::fs::read_to_string(template.replace("{id}", id)).ok()?;
        text.trim().parse().ok()
    })
}

fn shared_report(registry: &Registry, probe: &dyn InstanceProbe) -> Vec<SharedService> {
    registry
        .shared_servers
        .iter()
        .map(|server| {
            let (state, memory_bytes) = probe.shared_state(server);
            SharedService {
                name: server.name.clone(),
                image: server.image.clone(),
                family: server.family.word(),
                state,
                memory_bytes,
                ports: shared_ports(server),
            }
        })
        .collect()
}

fn shared_ports(server: &SharedServerRecord) -> Vec<SharedPort> {
    let main = SharedPort {
        port: server.port,
        target: server.target,
        url: None,
    };
    let web = server
        .web_port
        .zip(server.family.web_container_port())
        .map(|(port, target)| SharedPort {
            port,
            target,
            url: Some(format!("http://localhost:{port}")),
        });
    std::iter::once(main).chain(web).collect()
}

/// Prints the instances of the machine.
pub fn run_ls(arguments: &LsArguments) -> Result<u8, ToolError> {
    let as_json = arguments.json;
    let machine = Machine::from_process()?;
    let runner = DockerRunner::for_listing();
    let listing = runner.list_containers().ok();
    let units = SystemdUserManager::new();
    let registry = registry_after_forgetting(&machine, &runner, &units, listing.as_ref())?;
    let global = GlobalConfig::load(&machine.paths.config_file).ok();
    let kept = kept_worktrees::list(machine.paths.state_directory());
    cleanup::launch_if_due(&machine, &registry, &kept, listing.as_ref(), &units);
    let worktrees_root = global
        .as_ref()
        .and_then(|global| global.worktrees_root(home_from_environment().as_deref()));
    let (running, containers) = listing
        .map(|listing| (listing.running_services, listing.containers))
        .unzip();
    let probe = SystemProbe {
        worktrees_root,
        state_directory: machine.paths.state_directory().to_path_buf(),
        ui_endpoint: ui_endpoint_of(&machine.paths, global.as_ref()),
        kept: kept.clone(),
        tunneler_host: global.and_then(|global| match global.tunneler {
            TunnelerSetting::Host(host) => Some(host),
            TunnelerSetting::NotSet | TunnelerSetting::Invalid { .. } => None,
        }),
        containers,
    };
    let report = list_report(&registry, running.as_ref(), &probe, &units, &survey_machine);
    let mut text = render(&report, &registry, arguments)?;
    if !as_json {
        text.push_str(&render_kept_worktrees(&kept));
    }
    write_stdout(&text)?;
    Ok(exit_code::SUCCESS)
}

/// The registry to list, once the gone instances that hold nothing are
/// forgotten.
fn registry_after_forgetting(
    machine: &Machine,
    runner: &dyn ComposeRunner,
    units: &dyn UnitManager,
    listing: Option<&ContainerListing>,
) -> Result<Registry, ToolError> {
    let registry = machine.store.read()?;
    if forget_empty_gone_instances(machine, runner, units, &SystemProcesses, listing, &registry) {
        return Ok(machine.store.read()?);
    }
    Ok(registry)
}

fn ui_endpoint_of(paths: &DevslotPaths, global: Option<&GlobalConfig>) -> UiEndpoint {
    let port = global.map_or(DEFAULT_UI_PORT, |global| global.ui.port());
    UiEndpoint {
        unit: ui_unit::unit_name(paths.state_directory()),
        port,
    }
}

fn render(
    report: &ListReport,
    registry: &Registry,
    arguments: &LsArguments,
) -> Result<String, ToolError> {
    if !arguments.json {
        let opted_out: Vec<String> = registry
            .opted_out
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        return Ok(render_list_text(report, &opted_out, arguments.all));
    }
    let mut json = serde_json::to_string_pretty(report)
        .map_err(|error| ToolError::WriteReport(std::io::Error::other(error)))?;
    json.push('\n');
    Ok(json)
}

/// One instance with what is known before the machine is surveyed.
struct Gathered<'a> {
    instance: &'a InstanceRecord,
    ports: Vec<EffectivePort>,
    app_probe: Option<AppProbe>,
}

/// The report of the registry; `running` holds the compose projects with a
/// running container and the services of those containers, `None` when Docker
/// could not tell.
/// `survey` looks at `/proc` once for the union of the ports of the instances.
pub fn list_report(
    registry: &Registry,
    running: Option<&RunningServices>,
    probe: &dyn InstanceProbe,
    units: &dyn UnitManager,
    survey: &dyn Fn(&[u16]) -> Survey,
) -> ListReport {
    let gathered: Vec<Gathered> = registry
        .instances
        .iter()
        .map(|instance| gather(instance, probe))
        .collect();
    let all_ports: Vec<u16> = gathered
        .iter()
        .flat_map(|entry| entry.ports.iter().map(|port| port.port))
        .collect();
    let found = survey(&all_ports);
    let probes: Vec<Option<AppProbe>> = gathered
        .iter()
        .map(|entry| entry.app_probe.clone())
        .collect();
    let endpoint = probe.ui_endpoint();
    let found_units = statuses(units, &probes, &found.listeners, &endpoint.unit);
    let apps = found_units.apps;
    let records = probe.records();
    let tunneler_host = probe.tunneler_host();
    let (projects, projects_partial) = probe.projects(registry);
    ListReport {
        projects,
        projects_partial,
        version: REPORT_VERSION,
        capabilities: CAPABILITIES.to_vec(),
        ui: ui_report(&endpoint, found_units.extra.as_ref()),
        shared: shared_report(registry, probe),
        kept_worktrees: probe
            .kept_worktrees()
            .iter()
            .map(|kept| listed_kept_worktree(kept, registry))
            .collect(),
        instances: gathered
            .iter()
            .zip(apps)
            .map(|(entry, app)| {
                let context = InstanceContext {
                    registry,
                    running,
                    probe,
                    records: &records,
                    found: &found,
                    tunneler_host: tunneler_host.as_ref(),
                };
                listed_instance(entry, app, &context)
            })
            .collect(),
    }
}

fn listed_kept_worktree(kept: &KeptWorktree, registry: &Registry) -> ListedKeptWorktree {
    ListedKeptWorktree {
        path: kept.path.display().to_string(),
        instance: registry
            .find(&kept.path)
            .map(|instance| instance.name.clone()),
        code: kept.code.word(),
        reason: sanitize(&kept.reason),
        date: kept.date.clone(),
    }
}

fn ui_report(endpoint: &UiEndpoint, details: Option<&UnitDetails>) -> UiReport {
    UiReport {
        state: details.map(|unit| {
            if is_server_running(unit) {
                UiState::Running
            } else {
                UiState::Stopped
            }
        }),
        port: endpoint.port,
        url: ui_unit::url(endpoint.port),
    }
}

fn is_server_running(details: &UnitDetails) -> bool {
    details.state.is_loaded
        && matches!(
            details.state.active,
            ActiveState::Active | ActiveState::Activating
        )
}

fn gather<'a>(instance: &'a InstanceRecord, probe: &dyn InstanceProbe) -> Gathered<'a> {
    let ports = effective_ports(instance, &probe.settings(instance));
    let app_probe = probe.has_run_key(instance).then(|| AppProbe {
        unit: unit_name(&instance.name),
        web_port: ports
            .iter()
            .find(|port| is_app_port(instance, port))
            .map(|port| port.port),
    });
    Gathered {
        instance,
        ports,
        app_probe,
    }
}

/// What is read once for the whole machine and shared by every instance.
struct InstanceContext<'a> {
    registry: &'a Registry,
    running: Option<&'a RunningServices>,
    probe: &'a dyn InstanceProbe,
    records: &'a [SessionRecord],
    found: &'a Survey,
    tunneler_host: Option<&'a TunnelerHost>,
}

fn listed_instance(entry: &Gathered, app: AppField, context: &InstanceContext) -> ListedInstance {
    let (probe, found) = (context.probe, context.found);
    let instance = entry.instance;
    ListedInstance {
        name: instance.name.clone(),
        project: instance
            .origin
            .as_ref()
            .map(|origin| origin.project.clone()),
        path: instance.path.display().to_string(),
        folder: probe.folder(instance),
        worktree: instance.origin.as_ref().map(|origin| origin.is_worktree),
        slot: instance.slot,
        host: instance.host.clone(),
        app_url: app_url(instance, &entry.ports),
        services_running: context
            .running
            .map(|projects| projects.contains_key(&instance.name)),
        branch: probe.branch(instance),
        app,
        sessions: sessions(instance, probe, context.records, found),
        other_listeners: other_listeners(entry, found),
        ports: entry
            .ports
            .iter()
            .map(|port| info_port(instance, port))
            .collect(),
        services: listed_services(instance, context.running),
        last_activity: probe.last_activity(instance).map(rfc_3339),
        description: instance.note.description.clone(),
        ticket: instance.note.ticket.as_ref().map(ListedTicket::from),
        tunneler: context.tunneler_host.and_then(|host| {
            tunneler_hint(
                host,
                &instance.name,
                context.registry.other_names(&instance.path),
            )
        }),
    }
}

fn listed_services(
    instance: &InstanceRecord,
    running: Option<&RunningServices>,
) -> Option<Vec<ListedService>> {
    let running_here = running.map(|projects| projects.get(&instance.name));
    instance.services.as_ref().map(|services| {
        services
            .iter()
            .filter(|service| !is_switched_service(instance, &service.name))
            .map(|service| ListedService {
                name: service.name.clone(),
                image: service.image.clone(),
                build: service.is_built,
                running: running_here
                    .map(|names| names.is_some_and(|names| names.contains(&service.name))),
            })
            .collect()
    })
}

fn sessions(
    instance: &InstanceRecord,
    probe: &dyn InstanceProbe,
    records: &[SessionRecord],
    found: &Survey,
) -> Vec<ListedSession> {
    sessions_of(
        &instance.path,
        &probe.leases(instance),
        records,
        &found.claudes,
    )
}

fn other_listeners(entry: &Gathered, found: &Survey) -> Vec<OtherListener> {
    let unit = unit_name(&entry.instance.name);
    let ports: Vec<u16> = entry.ports.iter().map(|port| port.port).collect();
    found
        .listeners
        .iter()
        .filter(|listener| is_foreign(listener, &ports, &unit))
        .take(MAX_OTHER_LISTENERS)
        .map(|listener| OtherListener {
            port: listener.port,
            pid: listener.pid,
            comm: sanitize(&listener.comm),
        })
        .collect()
}

fn is_foreign(listener: &ListenerProcess, ports: &[u16], unit: &str) -> bool {
    ports.contains(&listener.port) && !belongs_to_unit(&listener.cgroup, unit)
}

fn sanitize(text: &str) -> String {
    text.chars()
        .filter(|character| !is_hidden_character(*character))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashMap};
    use std::path::PathBuf;
    use std::time::Duration;

    use pretty_assertions::assert_eq;
    use serde_json::{Value, json};

    use super::*;
    use crate::app_unit::ActiveState;
    use crate::app_unit::testing::FakeUnits;
    use crate::discovery::PortKind;
    use crate::instance_processes::{ClaudeProcess, SessionProcess};
    use crate::kept_worktrees::KeptCode;
    use crate::port_range::PortRange;
    use crate::project_config::LOCAL_CONFIG_FILE;
    use crate::registry::record::{AssignedPort, CheckoutOrigin, PortDetail, RegisteredService};
    use crate::tunneler::TunnelerHost;

    #[derive(Default)]
    struct FakeProbe {
        forced: HashMap<String, Vec<EnvSetting>>,
        run_keys: Vec<String>,
        branches: HashMap<String, String>,
        leases: HashMap<String, Vec<SessionLease>>,
        records: Vec<SessionRecord>,
        activity: HashMap<String, SystemTime>,
        kept: Vec<KeptWorktree>,
        tunneler_host: Option<TunnelerHost>,
    }

    impl InstanceProbe for FakeProbe {
        fn last_activity(&self, instance: &InstanceRecord) -> Option<SystemTime> {
            self.activity.get(&instance.name).copied()
        }

        fn kept_worktrees(&self) -> Vec<KeptWorktree> {
            self.kept.clone()
        }

        fn tunneler_host(&self) -> Option<TunnelerHost> {
            self.tunneler_host.clone()
        }

        fn ui_endpoint(&self) -> UiEndpoint {
            UiEndpoint {
                unit: "devslot-ui.service".to_owned(),
                port: 19999,
            }
        }

        fn settings(&self, instance: &InstanceRecord) -> Vec<EnvSetting> {
            self.forced.get(&instance.name).cloned().unwrap_or_default()
        }

        fn has_run_key(&self, instance: &InstanceRecord) -> bool {
            self.run_keys.contains(&instance.name)
        }

        fn branch(&self, instance: &InstanceRecord) -> Option<String> {
            self.branches.get(&instance.name).cloned()
        }

        fn leases(&self, instance: &InstanceRecord) -> Vec<SessionLease> {
            self.leases.get(&instance.name).cloned().unwrap_or_default()
        }

        fn records(&self) -> Vec<SessionRecord> {
            self.records.clone()
        }
    }

    #[test]
    fn should_list_the_shared_server_and_mark_the_port_of_a_switched_instance() {
        let mut registry = registry_of(vec![instance("app-main", 1, 20050)]);
        registry
            .shared_servers
            .push(crate::shared::model::SharedServerRecord {
                name: "devslot-postgres-18".to_owned(),
                image: "postgres:18".to_owned(),
                family: crate::shared::model::SharedFamily::Postgres,
                port: 20001,
                target: 5432,
                web_port: None,
                volume: "devslot-postgres-18-data".to_owned(),
            });
        registry.instances[0].ports.push(AssignedPort {
            variable: "DB_PORT".to_owned(),
            port: 20051,
            detail: PortDetail {
                kind: PortKind::Service,
                service: Some("postgres".to_owned()),
                target: Some(5432),
                default: None,
            },
        });
        registry.instances[0].shared = vec![crate::shared::model::SharedUse {
            service: "postgres".to_owned(),
            image: "postgres:18".to_owned(),
            family: crate::shared::model::SharedFamily::Postgres,
            port_variable: "DB_PORT".to_owned(),
            scale_variable: "POSTGRES_SCALE".to_owned(),
            service_variables: crate::shared::model::ServiceVariables::Postgres {
                user: "DB_USER".to_owned(),
                password: "DB_PASSWORD".to_owned(),
                database: "DB_NAME".to_owned(),
            },
            is_active: true,
            has_test_database: false,
            assignment: Some(crate::shared::model::SharedAssignment {
                server: "devslot-postgres-18".to_owned(),
                port: 20001,
                is_created: true,
                access: crate::shared::model::Access::Database(
                    crate::shared::model::DatabaseAccess {
                        database: "app_main".to_owned(),
                        role: "ds_app_main".to_owned(),
                        test: None,
                    },
                ),
            }),
        }];

        let report = list_report(
            &registry,
            None,
            &FakeProbe::default(),
            &FakeUnits::default(),
            &nothing_found,
        );

        let printed = serde_json::to_value(report).unwrap();
        assert_eq!(
            printed["shared"],
            json!([{
                "name": "devslot-postgres-18",
                "image": "postgres:18",
                "family": "postgres",
                "state": null,
                "memory_bytes": null,
                "ports": [{"port": 20001, "target": 5432}]
            }])
        );
        let port = &printed["instances"][0]["ports"][1];
        assert_eq!(port["port"], json!(20001));
        assert_eq!(
            port["shared"],
            json!({"server": "devslot-postgres-18", "database": "app_main"})
        );
        assert!(!printed.to_string().contains("ds_app_main"));
    }

    #[test]
    fn should_list_both_mailbox_ports_with_a_url_on_the_web_one_only() {
        let record = with_services(
            instance("app-main", 1, 20050),
            vec![registered("mailpit", Some("axllent/mailpit:v1.28"), false)],
        );
        let mut registry = registry_of(vec![record]);
        registry
            .shared_servers
            .push(crate::shared::model::SharedServerRecord {
                name: "devslot-mailpit-v1-28".to_owned(),
                image: "axllent/mailpit:v1.28".to_owned(),
                family: crate::shared::model::SharedFamily::Mailpit,
                port: 20001,
                target: 1025,
                web_port: Some(20002),
                volume: "devslot-mailpit-v1-28-data".to_owned(),
            });
        for (variable, port, target) in [("SMTP_PORT", 20051, 1025), ("UI_PORT", 20052, 8025)] {
            registry.instances[0].ports.push(AssignedPort {
                variable: variable.to_owned(),
                port,
                detail: PortDetail {
                    kind: PortKind::Service,
                    service: Some("mailpit".to_owned()),
                    target: Some(target),
                    default: None,
                },
            });
        }
        registry.instances[0].shared = vec![crate::shared::model::SharedUse {
            service: "mailpit".to_owned(),
            image: "axllent/mailpit:v1.28".to_owned(),
            family: crate::shared::model::SharedFamily::Mailpit,
            port_variable: "SMTP_PORT".to_owned(),
            scale_variable: "MAILPIT_SCALE".to_owned(),
            service_variables: crate::shared::model::ServiceVariables::Mailpit {
                web_port: "UI_PORT".to_owned(),
            },
            is_active: true,
            has_test_database: false,
            assignment: Some(crate::shared::model::SharedAssignment {
                server: "devslot-mailpit-v1-28".to_owned(),
                port: 20001,
                is_created: true,
                access: crate::shared::model::Access::Mailbox { web_port: 20002 },
            }),
        }];

        let report = list_report(
            &registry,
            None,
            &FakeProbe::default(),
            &FakeUnits::default(),
            &nothing_found,
        );

        let printed = serde_json::to_value(report).unwrap();
        assert_eq!(
            printed["shared"][0]["ports"],
            json!([
                {"port": 20001, "target": 1025},
                {"port": 20002, "target": 8025, "url": "http://localhost:20002"}
            ])
        );
        let ports = &printed["instances"][0]["ports"];
        let shared = json!({"server": "devslot-mailpit-v1-28"});
        assert_eq!(ports[1]["port"], json!(20001));
        assert_eq!(ports[1]["shared"], shared);
        assert_eq!(ports[2]["port"], json!(20002));
        assert_eq!(ports[2]["url"], json!("http://localhost:20002"));
        assert_eq!(ports[2]["shared"], shared);
    }

    fn nothing_found(_: &[u16]) -> Survey {
        Survey::default()
    }

    fn web_port(variable: &str, port: u16) -> AssignedPort {
        AssignedPort {
            variable: variable.to_owned(),
            port,
            detail: PortDetail {
                kind: PortKind::Web,
                service: None,
                target: None,
                default: None,
            },
        }
    }

    fn instance(name: &str, slot: u32, first_port: u16) -> InstanceRecord {
        InstanceRecord {
            path: PathBuf::from(format!("/work/{name}")),
            name: name.to_owned(),
            slot,
            range: PortRange {
                first: first_port,
                last: first_port + 49,
            },
            ports: vec![web_port("PORT", first_port)],
            host: format!("{name}.localhost"),
            web_port_variable: None,
            origin: None,
            services: None,
            shared: Vec::new(),
            is_host_unsaved: false,
            note: crate::worktree_note::WorktreeNote::default(),
        }
    }

    fn with_web_variable(mut record: InstanceRecord) -> InstanceRecord {
        record.web_port_variable = Some("PORT".to_owned());
        record
    }

    fn origin(project: &str, is_worktree: bool) -> CheckoutOrigin {
        CheckoutOrigin {
            project: project.to_owned(),
            is_worktree,
        }
    }

    fn registry_of(instances: Vec<InstanceRecord>) -> Registry {
        Registry {
            instances,
            opted_out: Vec::new(),
            shared_servers: Vec::new(),
        }
    }

    fn session(pid: i32) -> SessionProcess {
        SessionProcess { pid, start_time: 5 }
    }

    fn listener(port: u16, pid: i32, comm: &str, unit: Option<&str>) -> ListenerProcess {
        ListenerProcess {
            port,
            pid,
            comm: comm.to_owned(),
            cgroup: match unit {
                Some(unit) => format!("0::/user.slice/user@1000.service/devslot.slice/{unit}\n"),
                None => "0::/user.slice/user@1000.service/app.slice/tmux.scope\n".to_owned(),
            },
        }
    }

    fn golden_registry() -> Registry {
        let mut main = with_web_variable(instance("app-main", 1, 20050));
        main.origin = Some(origin("my-links", false));
        main.ports.push(AssignedPort {
            variable: "DB_PORT".to_owned(),
            port: 20051,
            detail: PortDetail {
                kind: PortKind::Service,
                service: Some("postgres".to_owned()),
                target: Some(5432),
                default: None,
            },
        });
        let mut linked = with_web_variable(instance("app-linked", 2, 20100));
        linked.origin = Some(origin("my-links", true));
        linked.note = crate::worktree_note::WorktreeNote {
            description: Some("Fix the login redirect".to_owned()),
            ticket: crate::worktree_note::parse_ticket(
                "https://app.notion.com/p/432af51c3428813c9358fad5ac4ee5c5",
            )
            .ok(),
        };
        let forced = instance("app-forced", 3, 20150);
        let failed = instance("app-failed", 4, 20200);
        let killed = instance("app-killed", 5, 20250);
        let starting = with_web_variable(instance("app-starting", 6, 20300));
        registry_of(vec![main, linked, forced, failed, killed, starting])
    }

    fn golden_probe() -> FakeProbe {
        let forced = vec![EnvSetting {
            key: "PORT".to_owned(),
            value: "3333".to_owned(),
            file: LOCAL_CONFIG_FILE,
        }];
        FakeProbe {
            forced: HashMap::from([("app-forced".to_owned(), forced)]),
            run_keys: [
                "app-main",
                "app-linked",
                "app-failed",
                "app-killed",
                "app-starting",
            ]
            .map(str::to_owned)
            .to_vec(),
            branches: HashMap::from([
                ("app-main".to_owned(), "main".to_owned()),
                ("app-linked".to_owned(), "feat/ls-json".to_owned()),
            ]),
            leases: HashMap::from([(
                "app-linked".to_owned(),
                vec![SessionLease {
                    session: session(31),
                    session_id: Some("lease-id".to_owned()),
                }],
            )]),
            records: vec![SessionRecord {
                session: session(30),
                id: Some("0b6c1a52".to_owned()),
                title: Some("Refonte des tunnels".to_owned()),
                cwd: PathBuf::from("/work/app-main"),
            }],
            ..FakeProbe::default()
        }
    }

    fn golden_units() -> FakeUnits {
        FakeUnits::default()
            .with_running("devslot-ui.service")
            .with_running("devslot-app-app-main.service")
            .with_details(
                "devslot-app-app-main.service",
                Some(1_765_856_000),
                Some(38_797_312),
                Some(0),
            )
            .with_running("devslot-app-app-starting.service")
            .with_unit(
                "devslot-app-app-failed.service",
                ActiveState::Failed,
                "exit-code",
            )
            .with_details(
                "devslot-app-app-failed.service",
                Some(1_765_856_100),
                None,
                Some(3),
            )
            .with_unit(
                "devslot-app-app-killed.service",
                ActiveState::Failed,
                "oom-kill",
            )
            .with_details(
                "devslot-app-app-killed.service",
                Some(1_765_856_200),
                None,
                Some(0),
            )
    }

    fn golden_survey(_: &[u16]) -> Survey {
        Survey {
            claudes: vec![
                ClaudeProcess {
                    session: session(30),
                    cwd: PathBuf::from("/work/app-main/src"),
                },
                ClaudeProcess {
                    session: session(32),
                    cwd: PathBuf::from("/work/app-forced"),
                },
            ],
            listeners: vec![
                listener(20050, 900, "node", Some("devslot-app-app-main.service")),
                listener(3333, 901, "vite", None),
            ],
        }
    }

    fn expected_main() -> Value {
        json!(
        {
            "name": "app-main",
            "project": "my-links",
            "path": "/work/app-main",
            "folder": "present",
            "worktree": false,
            "slot": 1,
            "host": "app-main.localhost",
            "app_url": "http://app-main.localhost:20050",
            "services_running": true,
            "last_activity": null,
            "description": null,
            "ticket": null,
            "branch": "main",
            "app": {
                "state": "running",
                "since": "2025-12-16T03:33:20Z",
                "memory_bytes": 38_797_312
            },
            "sessions": [{"id": "0b6c1a52", "title": "Refonte des tunnels"}],
            "other_listeners": [],
            "ports": [
                {
                    "var": "PORT",
                    "port": 20050,
                    "kind": "web",
                    "url": "http://app-main.localhost:20050"
                },
                {
                    "var": "DB_PORT",
                    "port": 20051,
                    "kind": "service",
                    "service": "postgres",
                    "target": 5432
                }
            ]
        }
            )
    }

    fn expected_linked() -> Value {
        json!(
        {
            "name": "app-linked",
            "project": "my-links",
            "path": "/work/app-linked",
            "folder": "present",
            "worktree": true,
            "slot": 2,
            "host": "app-linked.localhost",
            "app_url": "http://app-linked.localhost:20100",
            "services_running": false,
            "last_activity": null,
            "description": "Fix the login redirect",
            "ticket": {
                "url": "https://app.notion.com/p/432af51c3428813c9358fad5ac4ee5c5",
                "host": "app.notion.com"
            },
            "branch": "feat/ls-json",
            "app": {"state": "stopped", "since": null},
            "sessions": [{"id": "lease-id", "title": null}],
            "other_listeners": [],
            "ports": [
                {
                    "var": "PORT",
                    "port": 20100,
                    "kind": "web",
                    "url": "http://app-linked.localhost:20100"
                }
            ]
        }
            )
    }

    fn expected_forced() -> Value {
        json!(
        {
            "name": "app-forced",
            "project": null,
            "path": "/work/app-forced",
            "folder": "present",
            "worktree": null,
            "slot": 3,
            "host": "app-forced.localhost",
            "app_url": null,
            "services_running": false,
            "last_activity": null,
            "description": null,
            "ticket": null,
            "branch": null,
            "sessions": [{"id": null, "title": null}],
            "other_listeners": [{"port": 3333, "pid": 901, "comm": "vite"}],
            "ports": [
                {
                    "var": "PORT",
                    "port": 3333,
                    "kind": "web",
                    "url": "http://localhost:3333",
                    "forced": true
                }
            ]
        }
            )
    }

    fn expected_failed() -> Value {
        json!(
        {
            "name": "app-failed",
            "project": null,
            "path": "/work/app-failed",
            "folder": "present",
            "worktree": null,
            "slot": 4,
            "host": "app-failed.localhost",
            "app_url": null,
            "services_running": false,
            "last_activity": null,
            "description": null,
            "ticket": null,
            "branch": null,
            "app": {
                "state": "failed",
                "since": "2025-12-16T03:35:00Z",
                "failure": "exit-code",
                "exit_status": 3
            },
            "sessions": [],
            "other_listeners": [],
            "ports": [
                {
                    "var": "PORT",
                    "port": 20200,
                    "kind": "web",
                    "url": "http://localhost:20200"
                }
            ]
        }
            )
    }

    fn expected_killed() -> Value {
        json!(
        {
            "name": "app-killed",
            "project": null,
            "path": "/work/app-killed",
            "folder": "present",
            "worktree": null,
            "slot": 5,
            "host": "app-killed.localhost",
            "app_url": null,
            "services_running": false,
            "last_activity": null,
            "description": null,
            "ticket": null,
            "branch": null,
            "app": {
                "state": "failed",
                "since": "2025-12-16T03:36:40Z",
                "failure": "oom-kill"
            },
            "sessions": [],
            "other_listeners": [],
            "ports": [
                {
                    "var": "PORT",
                    "port": 20250,
                    "kind": "web",
                    "url": "http://localhost:20250"
                }
            ]
        }
            )
    }

    fn expected_starting() -> Value {
        json!(
        {
            "name": "app-starting",
            "project": null,
            "path": "/work/app-starting",
            "folder": "present",
            "worktree": null,
            "slot": 6,
            "host": "app-starting.localhost",
            "app_url": "http://app-starting.localhost:20300",
            "services_running": false,
            "last_activity": null,
            "description": null,
            "ticket": null,
            "branch": null,
            "app": {"state": "starting", "since": null},
            "sessions": [],
            "other_listeners": [],
            "ports": [
                {
                    "var": "PORT",
                    "port": 20300,
                    "kind": "web",
                    "url": "http://app-starting.localhost:20300"
                }
            ]
        }
            )
    }

    #[test]
    fn should_print_the_v1_contract_when_the_registry_covers_every_case() {
        let running: RunningServices = [("app-main".to_owned(), BTreeSet::new())].into();

        let report = list_report(
            &golden_registry(),
            Some(&running),
            &golden_probe(),
            &golden_units(),
            &golden_survey,
        );

        let printed = serde_json::to_value(report).unwrap();
        assert_eq!(printed["version"], json!(1));
        assert_eq!(
            printed["capabilities"],
            json!([
                "activity", "app", "describe", "folder", "instance", "kept", "logs", "projects",
                "restart", "services", "sessions", "shared", "ui"
            ])
        );
        assert_eq!(printed["projects"], json!([]));
        assert_eq!(printed["projects_partial"], json!(false));
        assert_eq!(printed["kept_worktrees"], json!([]));
        assert_eq!(
            printed["ui"],
            json!({"state": "running", "port": 19999, "url": "http://localhost:19999"})
        );
        assert_eq!(printed["shared"], json!([]));
        assert_eq!(
            printed["instances"],
            json!([
                expected_main(),
                expected_linked(),
                expected_forced(),
                expected_failed(),
                expected_killed(),
                expected_starting()
            ])
        );
    }

    #[test]
    fn should_leave_the_state_unknown_when_docker_could_not_tell() {
        let report = list_report(
            &registry_of(vec![instance("app-1", 1, 20050)]),
            None,
            &FakeProbe::default(),
            &FakeUnits::default(),
            &nothing_found,
        );

        assert_eq!(report.instances[0].services_running, None);
    }

    #[test]
    fn should_print_a_null_app_when_systemd_could_not_answer() {
        let probe = FakeProbe {
            run_keys: vec!["app-1".to_owned()],
            ..FakeProbe::default()
        };

        let report = list_report(
            &registry_of(vec![instance("app-1", 1, 20050)]),
            None,
            &probe,
            &FakeUnits::default().with_failing_details(),
            &nothing_found,
        );

        let printed = serde_json::to_value(report).unwrap();
        assert_eq!(printed["instances"][0]["app"], json!(null));
        assert!(
            printed["instances"][0]
                .as_object()
                .unwrap()
                .contains_key("app")
        );
    }

    #[test]
    fn should_omit_the_app_and_ask_systemd_only_for_the_interface_when_no_instance_has_a_run_key() {
        let units = FakeUnits::default();

        let report = list_report(
            &registry_of(vec![instance("app-1", 1, 20050)]),
            None,
            &FakeProbe::default(),
            &units,
            &nothing_found,
        );

        let printed = serde_json::to_value(report).unwrap();
        assert!(
            !printed["instances"][0]
                .as_object()
                .unwrap()
                .contains_key("app")
        );
        assert_eq!(units.calls(), vec!["details devslot-ui.service".to_owned()]);
    }

    #[test]
    fn should_say_the_interface_is_stopped_when_its_unit_is_absent_and_unknown_when_systemd_fails()
    {
        let report_with = |units: &FakeUnits| {
            serde_json::to_value(list_report(
                &registry_of(vec![]),
                None,
                &FakeProbe::default(),
                units,
                &nothing_found,
            ))
            .unwrap()
        };

        let stopped = report_with(&FakeUnits::default());
        let unknown = report_with(&FakeUnits::default().with_failing_details());

        assert_eq!(stopped["ui"]["state"], json!("stopped"));
        assert_eq!(unknown["ui"]["state"], json!(null));
        assert_eq!(unknown["ui"]["url"], json!("http://localhost:19999"));
    }

    #[test]
    fn should_survey_the_machine_once_for_the_ports_of_every_instance() {
        let seen = std::cell::RefCell::new(Vec::new());
        let survey = |ports: &[u16]| {
            seen.borrow_mut().push(ports.to_vec());
            Survey::default()
        };

        list_report(
            &registry_of(vec![instance("a", 1, 20050), instance("b", 2, 20100)]),
            None,
            &FakeProbe::default(),
            &FakeUnits::default(),
            &survey,
        );

        assert_eq!(seen.into_inner(), vec![vec![20050, 20100]]);
    }

    #[test]
    fn should_not_list_the_listener_of_the_app_unit_as_another_listener() {
        let found = |_: &[u16]| Survey {
            claudes: Vec::new(),
            listeners: vec![listener(
                20050,
                7,
                "node",
                Some("devslot-app-app-1.service"),
            )],
        };

        let report = list_report(
            &registry_of(vec![instance("app-1", 1, 20050)]),
            None,
            &FakeProbe::default(),
            &FakeUnits::default(),
            &found,
        );

        assert_eq!(report.instances[0].other_listeners, Vec::new());
    }

    fn registered(name: &str, image: Option<&str>, is_built: bool) -> RegisteredService {
        RegisteredService {
            name: name.to_owned(),
            image: image.map(str::to_owned),
            is_built,
        }
    }

    fn service_port(variable: &str, port: u16, service: &str, target: u16) -> AssignedPort {
        AssignedPort {
            variable: variable.to_owned(),
            port,
            detail: PortDetail {
                kind: PortKind::Service,
                service: Some(service.to_owned()),
                target: Some(target),
                default: None,
            },
        }
    }

    fn with_services(
        mut record: InstanceRecord,
        services: Vec<RegisteredService>,
    ) -> InstanceRecord {
        record.services = Some(services);
        record
    }

    fn report_of(record: InstanceRecord, running: Option<&RunningServices>) -> Value {
        let report = list_report(
            &registry_of(vec![record]),
            running,
            &FakeProbe::default(),
            &FakeUnits::default(),
            &nothing_found,
        );
        serde_json::to_value(report).unwrap()["instances"][0].clone()
    }

    #[test]
    fn should_not_list_the_own_service_a_shared_server_replaced() {
        let mut record = with_services(
            instance("app-1", 1, 20050),
            vec![
                registered("postgres", Some("postgres:18"), false),
                registered("worker", None, true),
            ],
        );
        record.shared = vec![crate::shared::model::SharedUse {
            service: "postgres".to_owned(),
            image: "postgres:18".to_owned(),
            family: crate::shared::model::SharedFamily::Postgres,
            port_variable: "DB_PORT".to_owned(),
            scale_variable: "POSTGRES_SCALE".to_owned(),
            service_variables: crate::shared::model::ServiceVariables::Postgres {
                user: "DB_USER".to_owned(),
                password: "DB_PASSWORD".to_owned(),
                database: "DB_NAME".to_owned(),
            },
            is_active: true,
            has_test_database: false,
            assignment: Some(crate::shared::model::SharedAssignment {
                server: "devslot-postgres-18".to_owned(),
                port: 20001,
                is_created: true,
                access: crate::shared::model::Access::Database(
                    crate::shared::model::DatabaseAccess {
                        database: "app_1".to_owned(),
                        role: "ds_app_1".to_owned(),
                        test: None,
                    },
                ),
            }),
        }];

        let printed = report_of(record, None);

        assert_eq!(
            printed["services"],
            json!([{"name": "worker", "image": null, "build": true, "running": null}])
        );
    }

    #[test]
    fn should_print_a_service_that_only_builds_with_a_null_image_and_build_true() {
        let record = with_services(
            instance("app-1", 1, 20050),
            vec![registered("web", None, true)],
        );

        let printed = report_of(record, None);

        assert_eq!(
            printed["services"],
            json!([{"name": "web", "image": null, "build": true, "running": null}])
        );
    }

    #[test]
    fn should_omit_the_services_when_the_entry_predates_them() {
        let printed = report_of(instance("app-1", 1, 20050), None);

        assert!(!printed.as_object().unwrap().contains_key("services"));
    }

    #[test]
    fn should_print_an_empty_list_when_the_compose_file_has_no_service() {
        let printed = report_of(with_services(instance("app-1", 1, 20050), Vec::new()), None);

        assert_eq!(printed["services"], json!([]));
    }

    #[test]
    fn should_mark_each_service_by_its_own_container_when_docker_answers() {
        let record = with_services(
            instance("app-1", 1, 20050),
            vec![
                registered("postgres", Some("postgres:18"), false),
                registered("mailpit", Some("axllent/mailpit:v1.28"), false),
            ],
        );
        let running: RunningServices =
            [("app-1".to_owned(), BTreeSet::from(["postgres".to_owned()]))].into();

        let printed = report_of(record, Some(&running));

        assert_eq!(printed["services"][0]["running"], json!(true));
        assert_eq!(printed["services"][1]["running"], json!(false));
    }

    #[test]
    fn should_give_the_web_port_of_mailpit_a_url_and_the_database_port_none() {
        let mut record = with_services(
            instance("app-1", 1, 20050),
            vec![
                registered("postgres", Some("postgres:18"), false),
                registered("mailpit", Some("axllent/mailpit:v1.28"), false),
            ],
        );
        record.ports = vec![
            service_port("DB_PORT", 20051, "postgres", 5432),
            service_port("MAIL_WEB_PORT", 20052, "mailpit", 8025),
            service_port("MAIL_SMTP_PORT", 20053, "mailpit", 1025),
        ];

        let printed = report_of(record, None);

        assert_eq!(printed["ports"][0].get("url"), None);
        assert_eq!(printed["ports"][1]["url"], json!("http://localhost:20052"));
        assert_eq!(printed["ports"][1]["kind"], json!("service"));
        assert_eq!(printed["ports"][2].get("url"), None);
    }

    #[test]
    fn should_print_the_default_port_when_known_and_omit_it_otherwise() {
        let mut record = instance("app-1", 1, 20050);
        record.ports = vec![
            service_port("DB_PORT", 20051, "postgres", 5432),
            service_port("CACHE_PORT", 20052, "redis", 6379),
        ];
        record.ports[0].detail.default = Some(5432);

        let printed = report_of(record, None);

        assert_eq!(printed["ports"][0]["default"], json!(5432));
        assert_eq!(printed["ports"][1].get("default"), None);
    }

    #[test]
    fn should_print_the_last_activity_as_an_rfc_3339_date() {
        let probe = FakeProbe {
            activity: HashMap::from([(
                "app-1".to_owned(),
                SystemTime::UNIX_EPOCH + Duration::from_secs(1_765_856_000),
            )]),
            ..FakeProbe::default()
        };

        let report = list_report(
            &registry_of(vec![instance("app-1", 1, 20050)]),
            None,
            &probe,
            &FakeUnits::default(),
            &nothing_found,
        );

        assert_eq!(
            report.instances[0].last_activity.as_deref(),
            Some("2025-12-16T03:33:20Z")
        );
    }

    #[test]
    fn should_print_the_tunneler_link_only_when_a_host_is_configured() {
        let with_host = FakeProbe {
            tunneler_host: Some(TunnelerHost::parse("vega").unwrap()),
            ..FakeProbe::default()
        };
        let report_with = |probe: &FakeProbe| {
            list_report(
                &registry_of(vec![instance("app-1", 1, 20050)]),
                None,
                probe,
                &FakeUnits::default(),
                &nothing_found,
            )
        };

        let configured = serde_json::to_value(report_with(&with_host)).unwrap();
        let unset = serde_json::to_value(report_with(&FakeProbe::default())).unwrap();

        assert_eq!(
            configured["instances"][0]["tunneler"]["command"],
            json!("tunneler devslot vega app-1")
        );
        assert!(
            !unset["instances"][0]
                .as_object()
                .unwrap()
                .contains_key("tunneler")
        );
    }

    #[test]
    fn should_name_the_instance_registered_at_the_path_of_a_kept_worktree() {
        let kept = |path: &str| KeptWorktree {
            path: PathBuf::from(path),
            code: KeptCode::UnsavedWork,
            reason: "it holds unsaved work".to_owned(),
            date: "2026-12-16".to_owned(),
            commit: None,
        };
        let probe = FakeProbe {
            kept: vec![kept("/work/app-1"), kept("/work/elsewhere")],
            ..FakeProbe::default()
        };

        let report = list_report(
            &registry_of(vec![instance("app-1", 1, 20050)]),
            None,
            &probe,
            &FakeUnits::default(),
            &nothing_found,
        );

        let printed = serde_json::to_value(report).unwrap();
        assert_eq!(
            printed["kept_worktrees"],
            json!([
                {"path": "/work/app-1", "instance": "app-1", "code": "unsaved_work",
                 "reason": "it holds unsaved work", "date": "2026-12-16"},
                {"path": "/work/elsewhere", "instance": null, "code": "unsaved_work",
                 "reason": "it holds unsaved work", "date": "2026-12-16"}
            ])
        );
    }
}
