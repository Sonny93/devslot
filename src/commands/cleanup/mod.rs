//! The automatic cleanup: a removal Claude Code asked for and that was refused
//! is tried again once nothing stands in its way, and the app and containers of
//! an instance whose worktree is gone are stopped. `ds ls` only looks for
//! such cases and launches the cleanup as a systemd service, one at a time, so
//! that the work ends even when whoever listed goes away.

mod attempts;
mod candidates;
mod retry;
mod stop;

use std::path::Path;
use std::time::SystemTime;

use crate::app_unit::{ServiceSpec, SystemdUserManager, UnitManager};
use crate::commands::machine::Machine;
use crate::commands::service_environment::service_environment;
use crate::compose::runner::{ComposeRunner, ContainerListing, DockerRunner};
use crate::error::ToolError;
use crate::kept_worktrees::{self, KeptWorktree};
use crate::registry::record::Registry;
use crate::ui_unit::scoped_unit_name;
use crate::worktree_lock::{LockPurpose, WorktreeLock};

use candidates::{Candidate, Observed};

const UNIT_BASE: &str = "devslot-cleanup";
const UNIT_DESCRIPTION: &str = "devslot cleanup";

/// Launches the cleanup service when something is due. Says nothing: the
/// listing that calls it must not fail or change because of it, and without
/// systemd there is no automatic cleanup.
pub fn launch_if_due(
    machine: &Machine,
    registry: &Registry,
    kept: &[KeptWorktree],
    listing: Option<&ContainerListing>,
    units: &SystemdUserManager,
) {
    let state_directory = machine.paths.state_directory();
    let observed = Observed {
        registry,
        kept,
        listing,
        units,
    };
    let now = SystemTime::now();
    let is_due = candidates::find(&observed)
        .iter()
        .any(|candidate| attempts::is_due(state_directory, &candidate.key(), now));
    if !is_due || !units.is_reachable() {
        return;
    }
    let _ = start_service(units, state_directory, &machine.paths.config_file);
}

fn start_service(
    units: &SystemdUserManager,
    state_directory: &Path,
    config_file: &Path,
) -> Result<(), ToolError> {
    let program = std::env::current_exe().map_err(ToolError::CurrentExecutable)?;
    let spec = ServiceSpec {
        unit: scoped_unit_name(UNIT_BASE, state_directory),
        description: UNIT_DESCRIPTION.to_owned(),
        command: vec![
            program.display().to_string(),
            "internal".to_owned(),
            "cleanup".to_owned(),
        ],
        environment: service_environment(units, config_file),
    };
    units.start_service(&spec)?;
    Ok(())
}

/// Handles every case that is due, one at a time and each under the lock of its
/// worktree. What fails is said on stderr, which systemd keeps in the journal.
pub fn run_cleanup() -> Result<(), ToolError> {
    let machine = Machine::from_process()?;
    let listing = DockerRunner::for_listing().list_containers().ok();
    let units = SystemdUserManager::new();
    let registry = machine.store.read()?;
    let kept = kept_worktrees::list(machine.paths.state_directory());
    let observed = Observed {
        registry: &registry,
        kept: &kept,
        listing: listing.as_ref(),
        units: &units,
    };
    for candidate in candidates::find(&observed) {
        handle(&candidate, &machine, &units)?;
    }
    Ok(())
}

/// The attempt is noted before the lock is taken: a worktree another command
/// holds is not asked about again at every listing.
fn handle(
    candidate: &Candidate,
    machine: &Machine,
    units: &SystemdUserManager,
) -> Result<(), ToolError> {
    let state_directory = machine.paths.state_directory();
    let key = candidate.key();
    let now = SystemTime::now();
    if !attempts::is_due(state_directory, &key, now) {
        return Ok(());
    }
    attempts::mark(state_directory, &key, now);
    let Some(_lock) = WorktreeLock::try_acquire(state_directory, &key, LockPurpose::Remove)? else {
        return Ok(());
    };
    match candidate {
        Candidate::Retry(_) => retry::retry_removal(&key, state_directory),
        Candidate::Stop(instance) => stop::stop_instance(instance, machine, units),
    }
    Ok(())
}
