//! `ds worktree rm --id` of a leftover: a folder of the worktrees root that git
//! does not know. Without any file, its empty folders go by `rmdir`; with
//! files, only a terminal with `--force` deletes it, after showing what it
//! holds. The data of its instance is deleted only once the folder is gone.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::folder_contents::{
    Contents, Obstacle, mount_points, read_contents, remove_empty_folders,
};
use super::gone_instance::{
    Deletion, Remains, SurveyError, databases_of, processes_in_folder, stop_activity, survey,
};
use super::machine::Machine;
use super::worktree_removal::{RemovalFailure, live_other_sessions};
use super::worktree_rm_gone::render_remains;
use super::worktree_rm_report::{
    Blocker, PreviewReport, REPORT_VERSION, RemainsReport, ReportedProcess, SharedDatabase,
    digest_of_leftover, failed_json, refusal_changed, refusal_of_blockers, removed_json,
    session_blocker, to_line,
};
use crate::app_unit::{SYSTEM_CGROUP_ROOT, SystemdUserManager, UnitManager};
use crate::cli::args::WorktreeRmArguments;
use crate::cli::confirm::{ConfirmationPolicy, exit_code_unless_confirmed};
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::compose::runner::{ComposeRunner, DockerRunner};
use crate::error::ToolError;
use crate::global_config::{GlobalConfig, home_from_environment};
use crate::instance_processes::{
    ProcessControl, ProcessSummary, Requester, SystemProcesses, is_session_alive,
};
use crate::inventory::is_unknown_to_git;
use crate::registry::record::InstanceRecord;
use crate::report::FolderState;
use crate::session_leases::SessionLease;
use crate::session_records::{self, is_hidden_character, visible};
use crate::shell_quote::shell_quote;
use crate::worktree_lock::{LockPurpose, WorktreeKey, WorktreeLock};

const COMMAND_NAME: &str = "ds worktree rm";
const LOCK_WAIT: Duration = Duration::from_secs(10);

struct LeftoverRemoval {
    path: PathBuf,
    id: String,
    instance: Option<InstanceRecord>,
    instances_inside: Vec<String>,
    worktrees_root: Option<PathBuf>,
    machine: Machine,
    runner: DockerRunner,
    units: SystemdUserManager,
}

/// What the folder holds and what stands in the way, read at one moment.
struct Examination {
    contents: Result<Contents, Obstacle>,
    remains: Result<Option<Remains>, SurveyError>,
    users: Vec<ProcessSummary>,
    sessions: Vec<SessionLease>,
    is_unknown_to_git: bool,
}

impl Examination {
    fn files(&self) -> usize {
        self.contents.as_ref().map_or(0, |contents| contents.files)
    }

    fn remains(&self) -> Option<&Remains> {
        self.remains.as_ref().ok().and_then(Option::as_ref)
    }
}

/// Shows what the leftover at `path` holds, asks, then deletes it.
pub(super) fn run_leftover_removal(
    arguments: &WorktreeRmArguments,
    path: &Path,
    id: &str,
) -> Result<u8, ToolError> {
    let removal = LeftoverRemoval::of(path, id)?;
    if let Some(reason) = removal.outside_the_worktrees_root() {
        eprintln!("ds: error: {reason}; nothing was removed");
        return Ok(exit_code::ERROR);
    }
    if arguments.json {
        return removal.run_json(arguments);
    }
    removal.run_in_terminal(arguments)
}

impl LeftoverRemoval {
    fn of(path: &Path, id: &str) -> Result<Self, ToolError> {
        let machine = Machine::from_process()?;
        let registry = machine.store.read()?;
        let global = GlobalConfig::load(&machine.paths.config_file)?;
        let instances_inside = registry
            .instances
            .iter()
            .filter(|instance| instance.path != path && instance.path.starts_with(path))
            .map(|instance| instance.name.clone())
            .collect();
        Ok(Self {
            path: path.to_path_buf(),
            id: id.to_owned(),
            instance: registry.find(path).cloned(),
            instances_inside,
            worktrees_root: global
                .worktrees_root(home_from_environment().as_deref())
                .and_then(|root| root.canonicalize().ok()),
            machine,
            runner: DockerRunner::from_environment(),
            units: SystemdUserManager::new(),
        })
    }

    /// Only a real folder strictly inside the worktrees root is deleted.
    fn outside_the_worktrees_root(&self) -> Option<String> {
        let is_inside = self
            .worktrees_root
            .as_ref()
            .is_some_and(|root| self.path != *root && self.path.starts_with(root));
        let is_real = self
            .path
            .canonicalize()
            .is_ok_and(|canonical| canonical == self.path);
        (!is_inside || !is_real).then(|| {
            format!(
                "{} is not a folder of the worktrees root",
                self.shown_path()
            )
        })
    }

    fn shown_path(&self) -> String {
        visible(&self.path.display().to_string())
    }

    fn examine(&self) -> Examination {
        let mounts = mount_points().map_err(|_| Obstacle::Unreadable(self.path.clone()));
        let owner = rustix::process::getuid().as_raw();
        Examination {
            contents: mounts.and_then(|mounts| read_contents(&self.path, owner, &mounts)),
            remains: self.remains(),
            users: self.users(),
            sessions: live_other_sessions(
                self.machine.paths.state_directory(),
                &self.key(),
                &SystemProcesses,
                Requester::Terminal,
            ),
            is_unknown_to_git: is_unknown_to_git(&self.path),
        }
    }

    fn remains(&self) -> Result<Option<Remains>, SurveyError> {
        self.instance
            .as_ref()
            .map(|instance| survey(&self.runner, &self.units, &SystemProcesses, instance))
            .transpose()
    }

    /// The programs that run in the folder, but for those devslot launched for
    /// its instance, which the removal stops.
    fn users(&self) -> Vec<ProcessSummary> {
        match &self.instance {
            Some(instance) => processes_in_folder(&SystemProcesses, instance),
            None => SystemProcesses.find(&self.path, None).others,
        }
    }

    fn key(&self) -> WorktreeKey {
        WorktreeKey::of_registered(&self.path)
    }

    fn blockers(&self, examination: &Examination, is_forced: bool) -> Vec<Blocker> {
        let records =
            session_records::live(self.machine.paths.state_directory(), &is_session_alive);
        let mut blockers: Vec<Blocker> = examination
            .contents
            .as_ref()
            .err()
            .map(obstacle_blocker)
            .into_iter()
            .collect();
        blockers.extend(
            self.instances_inside
                .iter()
                .map(|name| Blocker::HoldsInstance { name: name.clone() }),
        );
        if examination.files() > 0 && !is_forced {
            blockers.push(Blocker::HoldsFiles {
                count: examination.files(),
            });
        }
        blockers.extend(
            examination
                .sessions
                .iter()
                .map(|lease| session_blocker(lease, &records)),
        );
        blockers.extend(examination.users.iter().map(|process| Blocker::Process {
            pid: process.pid,
            comm: process.comm.clone(),
        }));
        if examination.remains.is_err() || !examination.is_unknown_to_git {
            blockers.push(Blocker::Unexamined);
        }
        blockers
    }

    fn report(&self, examination: &Examination) -> PreviewReport {
        let blockers = self.blockers(examination, false);
        let instance = self.instance.as_ref().map(|instance| instance.name.clone());
        let shared_databases: Vec<SharedDatabase> = self
            .instance
            .iter()
            .flat_map(databases_of)
            .map(SharedDatabase::from)
            .collect();
        let will_stop: Vec<ReportedProcess> = examination
            .remains()
            .iter()
            .flat_map(|remains| &remains.processes)
            .map(ReportedProcess::from)
            .collect();
        let remains = examination.remains().cloned().map(RemainsReport::from);
        let digest = self.digest(examination, remains.as_ref(), &will_stop, &shared_databases);
        PreviewReport {
            version: REPORT_VERSION,
            path: self.path.display().to_string(),
            folder: FolderState::Present,
            instance,
            branch: None,
            removable: blockers.is_empty(),
            blockers,
            digest,
            will_stop,
            left_running: examination
                .users
                .iter()
                .map(ReportedProcess::from)
                .collect(),
            deletes_ignored_files: examination.files() > 0,
            shared_databases,
            remains,
            empty_folders: examination
                .contents
                .as_ref()
                .ok()
                .filter(|contents| contents.files == 0)
                .map(|contents| contents.directories.len()),
            kept: None,
        }
    }

    fn digest(
        &self,
        examination: &Examination,
        remains: Option<&RemainsReport>,
        will_stop: &[ReportedProcess],
        shared_databases: &[SharedDatabase],
    ) -> String {
        digest_of_leftover(
            &self.path,
            examination
                .contents
                .as_ref()
                .ok()
                .map(|contents| contents.digest),
            self.instance
                .as_ref()
                .map(|instance| instance.name.as_str()),
            remains,
            will_stop,
            shared_databases,
        )
    }

    fn run_in_terminal(&self, arguments: &WorktreeRmArguments) -> Result<u8, ToolError> {
        let examination = self.examine();
        write_stdout(&self.render_preview(&examination))?;
        if arguments.dry_run {
            return Ok(exit_code::SUCCESS);
        }
        let blockers = self.blockers(&examination, arguments.force);
        if !blockers.is_empty() {
            self.explain(&blockers);
            return Ok(exit_code::ERROR);
        }
        let policy = ConfirmationPolicy::from(arguments.yes);
        let prompt = self.confirmation_prompt(&examination);
        if let Some(code) = exit_code_unless_confirmed(COMMAND_NAME, policy, &prompt) {
            return Ok(code);
        }
        let shown = self.report(&examination).digest;
        self.delete_under_lock(&shown, arguments.force, false)
    }

    fn run_json(&self, arguments: &WorktreeRmArguments) -> Result<u8, ToolError> {
        let report = self.report(&self.examine());
        if arguments.dry_run {
            write_stdout(&to_line(&report))?;
            return Ok(exit_code::SUCCESS);
        }
        let is_expected = arguments
            .expect
            .as_ref()
            .is_none_or(|expected| *expected == report.digest);
        if !is_expected {
            return self.refuse_changed(true);
        }
        if !report.removable {
            self.explain(&report.blockers);
            write_stdout(&refusal_of_blockers(&self.path, report.blockers))?;
            return Ok(exit_code::ERROR);
        }
        self.delete_under_lock(&report.digest, false, true)
    }

    fn refuse_changed(&self, is_json: bool) -> Result<u8, ToolError> {
        eprintln!(
            "ds: error: {} is not as it was previewed; nothing was removed",
            self.path.display()
        );
        if is_json {
            write_stdout(&refusal_changed(&self.path))?;
        }
        Ok(exit_code::ERROR)
    }

    /// Examines the folder again under its lock: it must still be what was
    /// shown.
    fn delete_under_lock(
        &self,
        shown_digest: &str,
        is_forced: bool,
        is_json: bool,
    ) -> Result<u8, ToolError> {
        let lock = WorktreeLock::acquire_within(
            self.machine.paths.state_directory(),
            &self.key(),
            LOCK_WAIT,
            LockPurpose::Remove,
        )?;
        let Some(_lock) = lock else {
            let busy = RemovalFailure::Busy(self.path.clone());
            busy.announce();
            if is_json {
                write_stdout(&failed_json(busy.to_string()))?;
            }
            return Ok(busy.exit_code());
        };
        let current = Self::of(&self.path, &self.id)?;
        let examination = current.examine();
        let is_unchanged = current.outside_the_worktrees_root().is_none()
            && current.report(&examination).digest == shown_digest
            && current.blockers(&examination, is_forced).is_empty();
        let Ok(contents) = &examination.contents else {
            return self.refuse_changed(is_json);
        };
        if !is_unchanged {
            return self.refuse_changed(is_json);
        }
        if current.instance.is_some() {
            if let Err(message) = current.stop_instance() {
                return report_failure(message, is_json);
            }
            if !current.is_still_as_examined(contents, is_forced) {
                return self.refuse_changed(is_json);
            }
        }
        match current.delete(contents) {
            Ok(()) => {
                eprintln!("ds: removed {}", self.path.display());
                if is_json {
                    write_stdout(&removed_json(&self.path, false, Vec::new()))?;
                }
                Ok(exit_code::SUCCESS)
            }
            Err(message) => report_failure(message, is_json),
        }
    }

    fn stop_instance(&self) -> Result<(), String> {
        let Some(instance) = &self.instance else {
            return Ok(());
        };
        stop_activity(&self.units, &SystemProcesses, &self.runner, &instance.name)
            .map_err(|error| format!("{}: {error}; nothing was deleted", instance.name))
    }

    /// Stopping takes seconds: whoever wrote in the folder, entered it or
    /// mounted a disk in it meanwhile keeps it.
    fn is_still_as_examined(&self, contents: &Contents, is_forced: bool) -> bool {
        let examination = self.examine();
        self.blockers(&examination, is_forced).is_empty()
            && examination
                .contents
                .as_ref()
                .is_ok_and(|now| now.digest == contents.digest)
    }

    /// The folder first, then the data, the instance being stopped: a folder
    /// that stays keeps the data of its instance.
    fn delete(&self, contents: &Contents) -> Result<(), String> {
        let removed = if contents.files == 0 {
            remove_empty_folders(contents)
        } else {
            std::fs::remove_dir_all(&self.path)
        };
        removed.map_err(|error| {
            format!(
                "could not delete {} ({error}); the data of its instance is kept",
                self.path.display()
            )
        })?;
        self.delete_instance_data()
    }

    fn delete_instance_data(&self) -> Result<(), String> {
        let Some(instance) = &self.instance else {
            return Ok(());
        };
        Deletion {
            machine: &self.machine,
            runner: &self.runner as &dyn ComposeRunner,
            units: &self.units as &dyn UnitManager,
            processes: &SystemProcesses,
            cgroup_root: Path::new(SYSTEM_CGROUP_ROOT),
        }
        .delete(instance)
        .map_err(|error| format!("{}: {error}; it stays in the registry", instance.name))
    }

    fn explain(&self, blockers: &[Blocker]) {
        for blocker in blockers {
            eprintln!(
                "ds: error: {} cannot be removed: {}",
                self.shown_path(),
                blocker.describe()
            );
        }
        let is_shown_safely = !self
            .path
            .display()
            .to_string()
            .contains(is_hidden_character);
        if blockers
            .iter()
            .any(|blocker| matches!(blocker, Blocker::ForeignOwner { .. }))
            && is_shown_safely
        {
            eprintln!(
                "ds: give it back to yourself first: sudo chown -R \"$USER\" {}",
                shell_quote(&self.path.display().to_string())
            );
        }
        if blockers
            .iter()
            .all(|blocker| matches!(blocker, Blocker::HoldsFiles { .. }))
        {
            eprintln!(
                "ds: to delete it with its files: ds worktree rm --id {} --force",
                self.id
            );
        }
    }

    fn render_preview(&self, examination: &Examination) -> String {
        let instance = self
            .instance
            .as_ref()
            .zip(examination.remains())
            .map_or_else(
                || "instance:             none\n".to_owned(),
                |(instance, remains)| render_remains(instance, remains),
            );
        format!(
            "leftover folder:      {}\n{}{instance}",
            self.shown_path(),
            describe_files(examination)
        )
    }

    fn confirmation_prompt(&self, examination: &Examination) -> String {
        let what = match examination.files() {
            0 => "the empty folder".to_owned(),
            count => format!("{count} file(s) git cannot check, in"),
        };
        let data = if self.instance.is_some() {
            " and the data of its instance"
        } else {
            ""
        };
        format!("Delete {what} {}{data}? [y/N] ", self.shown_path())
    }
}

fn describe_files(examination: &Examination) -> String {
    let Ok(contents) = &examination.contents else {
        return "files:                unknown\n".to_owned();
    };
    if contents.files == 0 {
        return "files:                none\n".to_owned();
    }
    let names: Vec<String> = contents
        .first_names
        .iter()
        .map(|name| visible(name))
        .collect();
    format!(
        "files:                {} ({} bytes), git cannot check them\nfirst files:          {}\n",
        contents.files,
        contents.bytes,
        names.join(", ")
    )
}

fn obstacle_blocker(obstacle: &Obstacle) -> Blocker {
    let shown = |path: &Path| path.display().to_string();
    match obstacle {
        Obstacle::NestedRepository(path) => Blocker::NestedRepository { path: shown(path) },
        Obstacle::MountPoint(path) => Blocker::MountPoint { path: shown(path) },
        Obstacle::ForeignOwner(path) => Blocker::ForeignOwner { path: shown(path) },
        Obstacle::Unreadable(_) => Blocker::Unexamined,
    }
}

fn report_failure(message: String, is_json: bool) -> Result<u8, ToolError> {
    eprintln!("ds: error: {message}");
    if is_json {
        write_stdout(&failed_json(message))?;
    }
    Ok(exit_code::ERROR)
}
