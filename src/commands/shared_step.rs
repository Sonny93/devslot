//! The shared servers, as the commands that start an instance see them.

use std::time::Duration;

use crate::checkout::Checkout;
use crate::commands::machine::Machine;
use crate::compose::selection::select_dev_compose;
use crate::deadline::Deadline;
use crate::env_sync::{BlockTarget, is_test_env_ignored, write_block};
use crate::error::ToolError;
use crate::global_config::{GlobalConfig, SlotGeometry};
use crate::port_probe::SystemPortProbe;
use crate::project_config::ProjectConfig;
use crate::registry::record::InstanceRecord;
use crate::shared::docker::DockerCli;
use crate::shared::environment::{test_settings_of, with_shared};
use crate::shared::error::SharedError;
use crate::shared::lifecycle::{Lifecycle, SERVER_LOCK_TIMEOUT};
use crate::shared::model::SharedFamily;

const READY_TIMEOUT: Duration = Duration::from_secs(90);
const FIRST_ACTIVATION_NOTICE: &str = "ds: the database of this instance now lives on a shared server and starts empty; the data of the compose volume stays untouched until ds reset or the removal of the instance";

/// Whether `instance` has a shared use that still needs its database.
pub fn needs_preparation(instance: &InstanceRecord) -> bool {
    instance
        .shared
        .iter()
        .any(|shared| shared.is_active && !shared.is_complete())
}

/// Makes the servers and the databases of `instance` exist, writes the
/// variables of the switch in `.env`, and returns the instance as the registry
/// holds it now. A switched instance only has its servers checked and started;
/// one without a shared use costs no Docker call.
pub fn prepare_shared(
    checkout: &Checkout,
    machine: &Machine,
    global: &GlobalConfig,
    instance: InstanceRecord,
) -> Result<InstanceRecord, ToolError> {
    if instance.shared.iter().all(|shared| !shared.is_active) {
        return Ok(instance);
    }
    let docker = DockerCli::from_environment();
    let lifecycle = Lifecycle {
        store: &machine.store,
        paths: &machine.paths,
        slots: global.slots,
        docker: &docker,
        probe: &SystemPortProbe,
        ready_timeout: READY_TIMEOUT,
        lock_timeout: SERVER_LOCK_TIMEOUT,
    };
    lifecycle.ensure_servers(&instance)?;
    if !needs_preparation(&instance) {
        return Ok(instance);
    }
    let Some(prepared) = lifecycle.prepare_instance(&instance.path)? else {
        return Ok(instance);
    };
    sync_block(checkout, &prepared.instance)?;
    if prepared.is_first_activation {
        eprintln!("{FIRST_ACTIVATION_NOTICE}");
    }
    Ok(prepared.instance)
}

fn sync_block(checkout: &Checkout, instance: &InstanceRecord) -> Result<(), ToolError> {
    let config = ProjectConfig::load(&checkout.root)?;
    let selection = select_dev_compose(&checkout.root, config.compose_file.as_deref());
    let settings = with_shared(&config.env, instance);
    let test_settings = test_settings_of(instance);
    for line in write_block(&BlockTarget {
        checkout,
        instance,
        selection: &selection,
        settings: &settings,
        test_settings: &test_settings,
        is_test_env_ignored: is_test_env_ignored(checkout)?,
    })? {
        eprintln!("{line}");
    }
    Ok(())
}

/// Whether `instance` holds something on a shared server.
pub fn has_shared_assignment(instance: &InstanceRecord) -> bool {
    instance
        .shared
        .iter()
        .any(|shared| shared.assignment.is_some())
}

/// Drops the databases of `instance` and removes the servers nobody uses any
/// more, before its registry entry is forgotten. An instance without a
/// database on a shared server costs no Docker call.
pub fn release_shared(
    machine: &Machine,
    instance: &InstanceRecord,
    deadline: Option<Deadline>,
) -> Result<(), SharedError> {
    if !has_shared_assignment(instance) {
        return Ok(());
    }
    let docker = DockerCli::from_environment();
    let lifecycle = Lifecycle {
        store: &machine.store,
        paths: &machine.paths,
        slots: SlotGeometry::default(),
        docker: &docker,
        probe: &SystemPortProbe,
        ready_timeout: READY_TIMEOUT,
        lock_timeout: deadline.map_or(SERVER_LOCK_TIMEOUT, |deadline| {
            deadline.remaining().min(SERVER_LOCK_TIMEOUT)
        }),
    };
    lifecycle.release_instance(instance)
}

/// Recreates the empty database of the switched uses of `instance` that
/// `service` names, or of all of them when `service` is `None`. Returns how
/// many were recreated.
pub fn reset_shared(
    machine: &Machine,
    instance: &InstanceRecord,
    service: Option<&str>,
) -> Result<usize, SharedError> {
    let selected = InstanceRecord {
        shared: instance
            .shared
            .iter()
            .filter(|shared| service.is_none_or(|name| shared.service == name))
            .cloned()
            .collect(),
        ..instance.clone()
    };
    let docker = DockerCli::from_environment();
    let lifecycle = Lifecycle {
        store: &machine.store,
        paths: &machine.paths,
        slots: SlotGeometry::default(),
        docker: &docker,
        probe: &SystemPortProbe,
        ready_timeout: READY_TIMEOUT,
        lock_timeout: SERVER_LOCK_TIMEOUT,
    };
    lifecycle.reset_instance(&selected)
}

/// The shared mailboxes among the uses that `service` names, or among all of
/// them when `service` is `None`: a reset of the instance keeps their mails.
pub fn kept_mailboxes<'a>(instance: &'a InstanceRecord, service: Option<&str>) -> Vec<&'a str> {
    instance
        .shared
        .iter()
        .filter(|shared| service.is_none_or(|name| shared.service == name))
        .filter(|shared| shared.is_switched() && shared.family == SharedFamily::Mailpit)
        .filter_map(|shared| shared.assignment.as_ref())
        .map(|assignment| assignment.server.as_str())
        .collect()
}

/// Whether `service` of `instance` runs on a shared server.
pub fn is_switched_service(instance: &InstanceRecord, service: &str) -> bool {
    instance
        .shared
        .iter()
        .any(|shared| shared.service == service && shared.is_switched())
}
