//! Stopping what still runs for an instance whose worktree is gone. Nothing is
//! deleted: volumes, database and registry entry stay.

use super::candidates::has_lost_its_worktree;
use crate::app_unit::SystemdUserManager;
use crate::commands::gone_instance::{processes_in_folder, stop_activity};
use crate::commands::machine::Machine;
use crate::compose::runner::DockerRunner;
use crate::instance_processes::{SystemProcesses, join_summaries};
use crate::registry::record::InstanceRecord;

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
    let runner = DockerRunner::from_environment();
    match stop_activity(units, &SystemProcesses, &runner, &instance.name) {
        Ok(()) => eprintln!(
            "ds: stopped {}, whose worktree is gone; its data is kept",
            instance.name
        ),
        Err(error) => eprintln!("ds: could not stop {}: {error}", instance.name),
    }
}
