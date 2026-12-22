//! Stopping what still runs for an instance whose worktree is gone. Nothing is
//! deleted: volumes, database and registry entry stay.

use std::path::Path;

use thiserror::Error;

use super::candidates::has_lost_its_worktree;
use crate::app_unit::{AppStopError, SystemdUserManager, stop_app};
use crate::commands::gone_instance::{
    ProcessesSurvived, processes_in_folder, stop_launched_processes,
};
use crate::commands::machine::Machine;
use crate::compose::runner::{ComposeRunner, DockerRunner, RunnerError};
use crate::instance_processes::{SystemProcesses, join_summaries};
use crate::registry::record::InstanceRecord;

const SYSTEM_CGROUP_ROOT: &str = "/sys/fs/cgroup";

#[derive(Debug, Error)]
enum StopError {
    #[error(transparent)]
    App(#[from] AppStopError),
    #[error(transparent)]
    Processes(#[from] ProcessesSurvived),
    #[error(transparent)]
    Containers(#[from] RunnerError),
}

/// Stops the app, the processes devslot launched and the containers of
/// `instance`, whose lock the caller holds. Everything is checked again first,
/// and a program somebody else runs in the folder keeps the instance running.
pub fn stop_instance(instance: &InstanceRecord, machine: &Machine, units: &SystemdUserManager) {
    let is_unchanged = machine
        .store
        .read()
        .is_ok_and(|registry| registry.find(&instance.path) == Some(instance));
    if !is_unchanged || !has_lost_its_worktree(instance) {
        return;
    }
    let others = processes_in_folder(&SystemProcesses, instance);
    if !others.is_empty() {
        eprintln!(
            "ds: {} stays up, programs run in its folder: {}",
            instance.name,
            join_summaries(&others)
        );
        return;
    }
    match stop_everything(&instance.name, units, &DockerRunner::from_environment()) {
        Ok(()) => eprintln!(
            "ds: stopped {}, whose worktree is gone; its data is kept",
            instance.name
        ),
        Err(error) => eprintln!("ds: could not stop {}: {error}", instance.name),
    }
}

fn stop_everything(
    name: &str,
    units: &SystemdUserManager,
    runner: &dyn ComposeRunner,
) -> Result<(), StopError> {
    stop_app(units, Path::new(SYSTEM_CGROUP_ROOT), name)?;
    stop_launched_processes(&SystemProcesses, name)?;
    runner.stop_containers(&runner.project_containers(name)?)?;
    Ok(())
}
