//! `ds info`: the name, slot and ports of the instance of this checkout.

use std::path::Path;

use crate::checkout::Checkout;
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::cli::render::render_info_text;
use crate::commands::machine::{Machine, locate_checkout};
use crate::compose::runner::{ComposeRunner, ComposeTarget, DockerRunner};
use crate::compose::selection::{DevComposeSelection, select_dev_compose};
use crate::effective_port::{EffectivePort, app_url, effective_ports, untracked_settings, url_of};
use crate::environment::{build_environment, compose_file_paths};
use crate::error::ToolError;
use crate::global_config::GlobalConfig;
use crate::project_config::ProjectConfig;
use crate::registry::record::{InstanceRecord, Registry};
use crate::report::{
    InfoPort, InfoReport, InfoShared, ListedTicket, REPORT_VERSION, RegisteredInfo,
    UnregisteredInfo,
};
use crate::services_state::ServicesState;
use crate::shared::model::{ServiceVariables, SharedAssignment, SharedUse};
use crate::tunneler::{TunnelerHost, TunnelerSetting, tunneler_hint};

const DETECTED_ORIGIN: &str = "detected";

/// Prints what is known about the instance, or that there is none.
pub fn run_info(as_json: bool) -> Result<u8, ToolError> {
    let checkout = locate_checkout()?;
    let machine = Machine::from_process()?;
    let registry = machine.store.read()?;
    let report = match registry.find(&checkout.root) {
        Some(instance) => InfoReport::Registered(Box::new(registered_info(
            &checkout,
            instance,
            tunneler_host_of(&machine.paths.config_file).as_ref(),
            &registry,
            &DockerRunner::from_environment(),
        )?)),
        None => InfoReport::Unregistered(UnregisteredInfo {
            version: REPORT_VERSION,
            registered: false,
            path: checkout.root.display().to_string(),
            opted_out: registry.is_opted_out(&checkout.root),
        }),
    };
    write_stdout(&render(&report, as_json)?)?;
    Ok(exit_code::SUCCESS)
}

fn render(report: &InfoReport, as_json: bool) -> Result<String, ToolError> {
    if !as_json {
        return Ok(render_info_text(report));
    }
    let mut json = serde_json::to_string_pretty(report)
        .map_err(|error| ToolError::WriteReport(std::io::Error::other(error)))?;
    json.push('\n');
    Ok(json)
}

/// The host `[tunneler] host` names. A global configuration that cannot be
/// read or a bad value is told on stderr and costs the hint only.
fn tunneler_host_of(config_file: &Path) -> Option<TunnelerHost> {
    let global = match GlobalConfig::load(config_file) {
        Ok(global) => global,
        Err(error) => {
            eprintln!("ds: warning: the Tunneler hint is left out: {error}");
            return None;
        }
    };
    match global.tunneler {
        TunnelerSetting::NotSet => None,
        TunnelerSetting::Host(host) => Some(host),
        TunnelerSetting::Invalid { reason } => {
            eprintln!(
                "ds: error: invalid [tunneler] host in {}: {reason}; the Tunneler hint is left out",
                config_file.display()
            );
            None
        }
    }
}

fn registered_info(
    checkout: &Checkout,
    instance: &InstanceRecord,
    tunneler_host: Option<&TunnelerHost>,
    registry: &Registry,
    runner: &dyn ComposeRunner,
) -> Result<RegisteredInfo, ToolError> {
    let config = ProjectConfig::load(&checkout.root)?;
    let services =
        ServicesState::of(&runner.containers(&status_target(checkout, instance, &config)?));
    describe_registered(
        checkout,
        instance,
        &config,
        tunneler_host,
        registry,
        services,
    )
}

/// What is known about a registered checkout, with `services` as its state
/// and a Tunneler hint when `tunneler_host` is given; `registry` tells whether
/// the short link of the instance is unambiguous.
pub fn describe_registered(
    checkout: &Checkout,
    instance: &InstanceRecord,
    config: &ProjectConfig,
    tunneler_host: Option<&TunnelerHost>,
    registry: &Registry,
    services: ServicesState,
) -> Result<RegisteredInfo, ToolError> {
    let selection = select_dev_compose(&checkout.root, config.compose_file.as_deref());
    let (compose_file, compose_file_origin) = match selection {
        DevComposeSelection::Selected(file) => {
            let origin = config.compose_file_origin.unwrap_or(DETECTED_ORIGIN);
            (Some(file), Some(origin.to_owned()))
        }
        DevComposeSelection::ConfiguredMissing(_) | DevComposeSelection::NoneFound => (None, None),
    };
    let settings = untracked_settings(&checkout.root, instance, config.env.clone());
    let ports = effective_ports(instance, &settings);
    Ok(RegisteredInfo {
        version: REPORT_VERSION,
        registered: true,
        name: instance.name.clone(),
        project: instance
            .origin
            .as_ref()
            .map(|origin| origin.project.clone()),
        path: instance.path.display().to_string(),
        worktree: instance.origin.as_ref().map(|origin| origin.is_worktree),
        slot: instance.slot,
        host: instance.host.clone(),
        app_url: app_url(instance, &ports),
        range: [instance.range.first, instance.range.last],
        compose_file,
        compose_file_origin,
        ports: ports.iter().map(|port| info_port(instance, port)).collect(),
        services,
        description: instance.note.description.clone(),
        ticket: instance.note.ticket.as_ref().map(ListedTicket::from),
        tunneler: tunneler_host.and_then(|host| {
            tunneler_hint(host, &instance.name, registry.other_names(&instance.path))
        }),
    })
}

/// The target of `ps`: the project and the compose files, with the ports and
/// ids of the instance but none of the `[env]` values, so a bad `[env]` never
/// stops `ds info` (`ds run` and `ds doctor` report it).
fn status_target(
    checkout: &Checkout,
    instance: &InstanceRecord,
    config: &ProjectConfig,
) -> Result<ComposeTarget, ToolError> {
    let selection = select_dev_compose(&checkout.root, config.compose_file.as_deref());
    let files = compose_file_paths(&checkout.root, &selection);
    let environment = build_environment(instance, files.as_deref(), &[])?;
    Ok(ComposeTarget {
        project_name: instance.name.clone(),
        files: files.unwrap_or_default(),
        working_directory: checkout.root.clone(),
        environment: environment
            .variables
            .into_iter()
            .map(|variable| (variable.name, variable.value))
            .collect(),
    })
}

/// The port of `instance` in the shape both `ds info` and `ds ls` print.
pub fn info_port(instance: &InstanceRecord, port: &EffectivePort) -> InfoPort {
    let shared = shared_of(instance, &port.variable);
    InfoPort {
        variable: port.variable.clone(),
        port: shared
            .as_ref()
            .map_or(port.port, |(server_port, _)| *server_port),
        kind: port.detail.kind,
        service: port.detail.service.clone(),
        target: port.detail.target,
        default: port.detail.default,
        url: url_of(
            instance,
            &EffectivePort {
                port: shared
                    .as_ref()
                    .map_or(port.port, |(server_port, _)| *server_port),
                ..port.clone()
            },
        ),
        forced: port.is_forced,
        shared: shared.map(|(_, shared)| shared),
    }
}

/// The port of the shared server `variable` points at, with what the instance
/// holds there.
fn shared_of(instance: &InstanceRecord, variable: &str) -> Option<(u16, InfoShared)> {
    instance
        .shared
        .iter()
        .filter(|shared| shared.is_switched())
        .find_map(|shared| {
            let assignment = shared.assignment.as_ref()?;
            let server_port = server_port_of(shared, assignment, variable)?;
            let database = assignment.database_access();
            Some((
                server_port,
                InfoShared {
                    server: assignment.server.clone(),
                    database: database.map(|access| access.database.clone()),
                    test_database: shared.test_database().map(str::to_owned),
                },
            ))
        })
}

fn server_port_of(
    shared: &SharedUse,
    assignment: &SharedAssignment,
    variable: &str,
) -> Option<u16> {
    if shared.port_variable == variable {
        return Some(assignment.port);
    }
    match &shared.service_variables {
        ServiceVariables::Mailpit { web_port } if web_port == variable => assignment.web_port(),
        ServiceVariables::Mailpit { .. } | ServiceVariables::Postgres { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::discovery::PortKind;
    use crate::port_range::PortRange;
    use crate::project_config::{EnvSetting, LOCAL_CONFIG_FILE};
    use crate::registry::record::{AssignedPort, CheckoutOrigin, PortDetail};

    fn assigned(variable: &str, port: u16, kind: PortKind) -> AssignedPort {
        AssignedPort {
            variable: variable.to_owned(),
            port,
            detail: PortDetail {
                kind,
                service: None,
                target: None,
                default: None,
            },
        }
    }

    fn instance(web_port_variable: Option<&str>) -> InstanceRecord {
        InstanceRecord {
            path: PathBuf::from("/work/app"),
            name: "app-3f2a".to_owned(),
            slot: 1,
            range: PortRange {
                first: 20050,
                last: 20099,
            },
            ports: vec![
                assigned("PORT", 20050, PortKind::Web),
                assigned("ADMIN_PORT", 20051, PortKind::Web),
                assigned("DB_PORT", 20052, PortKind::Service),
            ],
            host: "app-3f2a.localhost".to_owned(),
            web_port_variable: web_port_variable.map(str::to_owned),
            origin: None,
            services: None,
            shared: Vec::new(),
            is_host_unsaved: false,
            note: crate::worktree_note::WorktreeNote::default(),
        }
    }

    fn url_of(instance: &InstanceRecord, variable: &str) -> Option<String> {
        reported_port(instance, &[], variable).url
    }

    fn reported_port(
        instance: &InstanceRecord,
        settings: &[EnvSetting],
        variable: &str,
    ) -> InfoPort {
        let ports = effective_ports(instance, settings);
        let port = ports.iter().find(|port| port.variable == variable).unwrap();
        info_port(instance, port)
    }

    #[test]
    fn should_give_a_web_port_its_localhost_url_without_a_web_port_setting() {
        assert_eq!(
            url_of(&instance(None), "PORT").as_deref(),
            Some("http://localhost:20050")
        );
    }

    #[test]
    fn should_print_the_default_of_a_port_when_known_and_omit_the_key_otherwise() {
        let mut record = instance(None);
        record.ports[0].detail.default = Some(3333);

        let known = serde_json::to_value(reported_port(&record, &[], "PORT")).unwrap();
        let unknown = serde_json::to_value(reported_port(&record, &[], "DB_PORT")).unwrap();

        assert_eq!(known["default"], serde_json::json!(3333));
        assert_eq!(unknown.get("default"), None);
    }

    #[test]
    fn should_give_a_service_port_no_url() {
        assert_eq!(url_of(&instance(None), "DB_PORT"), None);
    }

    #[test]
    fn should_put_the_named_web_port_on_the_host_and_keep_the_others_on_localhost() {
        let instance = instance(Some("PORT"));

        assert_eq!(
            (
                url_of(&instance, "PORT").as_deref(),
                url_of(&instance, "ADMIN_PORT").as_deref()
            ),
            (
                Some("http://app-3f2a.localhost:20050"),
                Some("http://localhost:20051")
            )
        );
    }

    #[test]
    fn should_keep_every_url_on_localhost_when_the_named_variable_is_not_a_port_of_the_instance() {
        let instance = instance(Some("NOPE_PORT"));

        assert_eq!(
            url_of(&instance, "PORT").as_deref(),
            Some("http://localhost:20050")
        );
    }

    #[test]
    fn should_keep_every_url_on_localhost_when_the_named_variable_is_a_service_port() {
        let instance = instance(Some("DB_PORT"));

        assert_eq!(
            url_of(&instance, "PORT").as_deref(),
            Some("http://localhost:20050")
        );
    }

    #[test]
    fn should_give_the_app_url_in_the_report_only_with_a_named_web_port() {
        let checkout_root = tempfile::tempdir().unwrap();
        let checkout = Checkout::locate(checkout_root.path()).unwrap();
        let config = ProjectConfig::default();
        let describe = |instance: &InstanceRecord| {
            describe_registered(
                &checkout,
                instance,
                &config,
                None,
                &Registry::default(),
                ServicesState::Unknown,
            )
            .unwrap()
            .app_url
        };

        assert_eq!(
            (describe(&instance(Some("PORT"))), describe(&instance(None))),
            (Some("http://app-3f2a.localhost:20050".to_owned()), None)
        );
    }

    #[test]
    fn should_report_the_project_and_worktree_flag_when_the_record_has_an_origin() {
        let checkout_root = tempfile::tempdir().unwrap();
        let checkout = Checkout::locate(checkout_root.path()).unwrap();
        let mut record = instance(None);
        record.origin = Some(CheckoutOrigin {
            project: "my-links".to_owned(),
            is_worktree: true,
        });

        let report = describe_registered(
            &checkout,
            &record,
            &ProjectConfig::default(),
            None,
            &Registry::default(),
            ServicesState::Unknown,
        )
        .unwrap();

        assert_eq!(
            (report.project.as_deref(), report.worktree),
            (Some("my-links"), Some(true))
        );
    }

    #[test]
    fn should_report_no_project_and_no_worktree_flag_when_the_record_has_no_origin() {
        let checkout_root = tempfile::tempdir().unwrap();
        let checkout = Checkout::locate(checkout_root.path()).unwrap();

        let report = describe_registered(
            &checkout,
            &instance(None),
            &ProjectConfig::default(),
            None,
            &Registry::default(),
            ServicesState::Unknown,
        )
        .unwrap();

        assert_eq!((report.project, report.worktree), (None, None));
    }

    #[test]
    fn should_report_the_forced_port_with_its_url_and_the_mark() {
        let settings = [EnvSetting {
            key: "PORT".to_owned(),
            value: "3333".to_owned(),
            file: LOCAL_CONFIG_FILE,
        }];

        let port = reported_port(&instance(Some("PORT")), &settings, "PORT");

        assert_eq!(
            (port.port, port.url.as_deref(), port.forced),
            (3333, Some("http://app-3f2a.localhost:3333"), true)
        );
    }

    #[test]
    fn should_report_the_app_url_with_the_forced_port() {
        let checkout_root = tempfile::tempdir().unwrap();
        let status = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(checkout_root.path())
            .status()
            .unwrap();
        assert!(status.success());
        let checkout = Checkout::locate(checkout_root.path()).unwrap();
        let config = ProjectConfig {
            env: vec![EnvSetting {
                key: "PORT".to_owned(),
                value: "3333".to_owned(),
                file: LOCAL_CONFIG_FILE,
            }],
            ..ProjectConfig::default()
        };

        let info = describe_registered(
            &checkout,
            &instance(Some("PORT")),
            &config,
            None,
            &Registry::default(),
            ServicesState::Unknown,
        )
        .unwrap();

        assert_eq!(
            info.app_url.as_deref(),
            Some("http://app-3f2a.localhost:3333")
        );
    }

    #[test]
    fn should_report_the_tunneler_hint_when_a_host_is_given() {
        let checkout_root = tempfile::tempdir().unwrap();
        let checkout = Checkout::locate(checkout_root.path()).unwrap();
        let host = TunnelerHost::parse("vega").unwrap();

        let report = describe_registered(
            &checkout,
            &instance(None),
            &ProjectConfig::default(),
            Some(&host),
            &Registry::default(),
            ServicesState::Unknown,
        )
        .unwrap();

        assert_eq!(
            report.tunneler.map(|hint| hint.command),
            Some("tunneler devslot vega app-3f2a".to_owned())
        );
    }

    fn tunneler_url_with(neighbour: InstanceRecord) -> Option<String> {
        let checkout_root = tempfile::tempdir().unwrap();
        let checkout = Checkout::locate(checkout_root.path()).unwrap();
        let host = TunnelerHost::parse("vega").unwrap();
        let registry = Registry {
            instances: vec![instance(None), neighbour],
            ..Registry::default()
        };

        describe_registered(
            &checkout,
            &instance(None),
            &ProjectConfig::default(),
            Some(&host),
            &registry,
            ServicesState::Unknown,
        )
        .unwrap()
        .tunneler
        .map(|hint| hint.url)
    }

    fn neighbour(name: &str) -> InstanceRecord {
        InstanceRecord {
            path: PathBuf::from("/work/other"),
            name: name.to_owned(),
            ..instance(None)
        }
    }

    #[test]
    fn should_report_the_short_link_when_the_other_instances_end_with_another_hash() {
        assert_eq!(
            tunneler_url_with(neighbour("api-9c1d")).as_deref(),
            Some("tunneler://ds/vega/3f2a")
        );
    }

    #[test]
    fn should_report_the_long_link_when_another_instance_ends_with_the_same_hash() {
        assert_eq!(
            tunneler_url_with(neighbour("api-3f2a")).as_deref(),
            Some("tunneler://devslot/vega/app-3f2a")
        );
    }
}
