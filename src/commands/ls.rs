//! `ds ls`: every instance of the machine, from the registry, with whether
//! its services run, where its app is, its branch and its sessions. One Docker
//! call, one `systemctl` call and one pass over `/proc` for the whole machine,
//! no lock, no `git` or `claude` call. The files read per instance are small
//! and bounded: its `devslot.local.toml`, its `devslot.toml`, its `HEAD`.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::app_status::{AppProbe, statuses};
use crate::app_unit::belongs_to_unit;
use crate::app_unit::{ActiveState, SystemdUserManager, UnitDetails, UnitManager, unit_name};
use crate::branch::current_branch;
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::cli::render::{render_kept_worktrees, render_list_text};
use crate::commands::info::info_port;
use crate::commands::machine::Machine;
use crate::compose::runner::{ComposeRunner, DockerRunner};
use crate::effective_port::{
    EffectivePort, app_url, effective_ports, is_app_port, read_forcing_settings,
};
use crate::error::ToolError;
use crate::global_config::GlobalConfig;
use crate::instance_processes::{ListenerProcess, Survey, is_session_alive, survey_machine};
use crate::instance_sessions::sessions_of;
use crate::kept_worktrees;
use crate::paths::DevslotPaths;
use crate::project_config::{EnvSetting, ProjectConfig};
use crate::registry::record::{InstanceRecord, Registry};
use crate::report::{
    AppField, CAPABILITIES, ListReport, ListedInstance, ListedSession, OtherListener,
    REPORT_VERSION, UiReport, UiState,
};
use crate::session_leases::{self, SessionLease};
use crate::session_records::{self, SessionRecord, is_hidden_character};
use crate::ui_setting::DEFAULT_UI_PORT;
use crate::ui_unit;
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
}

struct SystemProbe {
    state_directory: PathBuf,
    ui_endpoint: UiEndpoint,
}

impl InstanceProbe for SystemProbe {
    fn ui_endpoint(&self) -> UiEndpoint {
        self.ui_endpoint.clone()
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
}

/// Prints the instances of the machine.
pub fn run_ls(as_json: bool) -> Result<u8, ToolError> {
    let machine = Machine::from_process()?;
    let registry = machine.store.read()?;
    let running = DockerRunner::from_environment().running_projects().ok();
    let probe = SystemProbe {
        state_directory: machine.paths.state_directory().to_path_buf(),
        ui_endpoint: ui_endpoint_of(&machine.paths),
    };
    let report = list_report(
        &registry,
        running.as_ref(),
        &probe,
        &SystemdUserManager::new(),
        &survey_machine,
    );
    let mut text = render(&report, &registry, as_json)?;
    if !as_json {
        text.push_str(&render_kept_worktrees(&kept_worktrees::list(
            machine.paths.state_directory(),
        )));
    }
    write_stdout(&text)?;
    Ok(exit_code::SUCCESS)
}

fn ui_endpoint_of(paths: &DevslotPaths) -> UiEndpoint {
    let port =
        GlobalConfig::load(&paths.config_file).map_or(DEFAULT_UI_PORT, |global| global.ui.port());
    UiEndpoint {
        unit: ui_unit::unit_name(paths.state_directory()),
        port,
    }
}

fn render(report: &ListReport, registry: &Registry, as_json: bool) -> Result<String, ToolError> {
    if !as_json {
        let opted_out: Vec<String> = registry
            .opted_out
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        return Ok(render_list_text(report, &opted_out));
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

/// The report of the registry; `running` holds the names of the compose
/// projects with a running container, `None` when Docker could not tell.
/// `survey` looks at `/proc` once for the union of the ports of the instances.
pub fn list_report(
    registry: &Registry,
    running: Option<&BTreeSet<String>>,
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
    ListReport {
        version: REPORT_VERSION,
        capabilities: CAPABILITIES.to_vec(),
        ui: ui_report(&endpoint, found_units.extra.as_ref()),
        shared: Vec::new(),
        instances: gathered
            .iter()
            .zip(apps)
            .map(|(entry, app)| listed_instance(entry, app, running, probe, &records, &found))
            .collect(),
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

fn listed_instance(
    entry: &Gathered,
    app: AppField,
    running: Option<&BTreeSet<String>>,
    probe: &dyn InstanceProbe,
    records: &[SessionRecord],
    found: &Survey,
) -> ListedInstance {
    let instance = entry.instance;
    ListedInstance {
        name: instance.name.clone(),
        project: instance
            .origin
            .as_ref()
            .map(|origin| origin.project.clone()),
        path: instance.path.display().to_string(),
        worktree: instance.origin.as_ref().map(|origin| origin.is_worktree),
        slot: instance.slot,
        host: instance.host.clone(),
        app_url: app_url(instance, &entry.ports),
        services_running: running.map(|names| names.contains(&instance.name)),
        branch: probe.branch(instance),
        app,
        sessions: sessions(instance, probe, records, found),
        other_listeners: other_listeners(entry, found),
        ports: entry
            .ports
            .iter()
            .map(|port| info_port(instance, port))
            .collect(),
    }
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
    use std::collections::HashMap;
    use std::path::PathBuf;

    use pretty_assertions::assert_eq;
    use serde_json::{Value, json};

    use super::*;
    use crate::app_unit::ActiveState;
    use crate::app_unit::testing::FakeUnits;
    use crate::discovery::PortKind;
    use crate::instance_processes::{ClaudeProcess, SessionProcess};
    use crate::port_range::PortRange;
    use crate::project_config::LOCAL_CONFIG_FILE;
    use crate::registry::record::{AssignedPort, CheckoutOrigin, PortDetail};

    #[derive(Default)]
    struct FakeProbe {
        forced: HashMap<String, Vec<EnvSetting>>,
        run_keys: Vec<String>,
        branches: HashMap<String, String>,
        leases: HashMap<String, Vec<SessionLease>>,
        records: Vec<SessionRecord>,
    }

    impl InstanceProbe for FakeProbe {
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
            is_host_unsaved: false,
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
            },
        });
        let mut linked = with_web_variable(instance("app-linked", 2, 20100));
        linked.origin = Some(origin("my-links", true));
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
            "worktree": false,
            "slot": 1,
            "host": "app-main.localhost",
            "app_url": "http://app-main.localhost:20050",
            "services_running": true,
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
            "worktree": true,
            "slot": 2,
            "host": "app-linked.localhost",
            "app_url": "http://app-linked.localhost:20100",
            "services_running": false,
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
            "worktree": null,
            "slot": 3,
            "host": "app-forced.localhost",
            "app_url": null,
            "services_running": false,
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
            "worktree": null,
            "slot": 4,
            "host": "app-failed.localhost",
            "app_url": null,
            "services_running": false,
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
            "worktree": null,
            "slot": 5,
            "host": "app-killed.localhost",
            "app_url": null,
            "services_running": false,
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
            "worktree": null,
            "slot": 6,
            "host": "app-starting.localhost",
            "app_url": "http://app-starting.localhost:20300",
            "services_running": false,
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
        let running: BTreeSet<String> = ["app-main".to_owned()].into();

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
            json!(["app", "instance", "logs", "restart", "sessions", "ui"])
        );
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
}
