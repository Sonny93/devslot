//! `ds worktree rm` of an instance whose folder is gone: lists what it left,
//! asks, deletes it and forgets the instance. No git command runs: there is no
//! worktree to examine, and the branch stays.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::gone_instance::{
    Deletion, DeletionError, Remains, SurveyError, databases_of, is_already_forgotten,
    processes_in_folder, survey,
};
use super::machine::Machine;
use super::worktree_removal::{RemovalFailure, describe_use_needing, live_other_sessions};
use super::worktree_rm_report::{
    Blocker, PreviewReport, REPORT_VERSION, RemainsReport, ReportedProcess, SharedDatabase,
    digest_of_gone, failed_json, refusal_changed, refusal_of_blockers, removed_json,
    report_of_failure, session_blocker, to_line,
};
use crate::app_unit::{SYSTEM_CGROUP_ROOT, SystemdUserManager, UnitManager};
use crate::cli::args::WorktreeRmArguments;
use crate::cli::confirm::{ConfirmationPolicy, can_ask, exit_code_unless_confirmed};
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::compose::runner::{ComposeRunner, DockerRunner};
use crate::error::ToolError;
use crate::instance_processes::ProcessSummary;
use crate::instance_processes::{Requester, SystemProcesses, is_session_alive};
use crate::registry::record::InstanceRecord;
use crate::report::FolderState;
use crate::session_leases::{SessionLease, join_descriptions};
use crate::session_records;
use crate::worktree_lock::{LockPurpose, WorktreeKey, WorktreeLock};

const COMMAND_NAME: &str = "ds worktree rm";
const NOTHING: &str = "none";
const LOCK_WAIT: Duration = Duration::from_secs(10);

struct GoneRemoval<'a> {
    instance: &'a InstanceRecord,
    machine: Machine,
    key: WorktreeKey,
    runner: DockerRunner,
    units: SystemdUserManager,
}

/// Shows what the gone `instance` left, asks when there is something to lose,
/// then deletes it and forgets the instance.
pub(super) fn run_gone_removal(
    arguments: &WorktreeRmArguments,
    instance: &InstanceRecord,
) -> Result<u8, ToolError> {
    let removal = GoneRemoval {
        instance,
        machine: Machine::from_process()?,
        key: WorktreeKey::of_registered(&instance.path),
        runner: DockerRunner::from_environment(),
        units: SystemdUserManager::new(),
    };
    if arguments.json {
        return removal.run_json(arguments);
    }
    removal.run_in_terminal(arguments)
}

impl GoneRemoval<'_> {
    fn survey(&self) -> Result<Remains, SurveyError> {
        survey(&self.runner, &self.units, &SystemProcesses, self.instance)
    }

    fn sessions(&self) -> Vec<SessionLease> {
        live_other_sessions(
            self.machine.paths.state_directory(),
            &self.key,
            &SystemProcesses,
            Requester::Terminal,
        )
    }

    fn lock(&self) -> Result<Option<WorktreeLock>, ToolError> {
        Ok(WorktreeLock::acquire_within(
            self.machine.paths.state_directory(),
            &self.key,
            LOCK_WAIT,
            LockPurpose::Remove,
        )?)
    }

    /// `ds ls` may have forgotten an empty instance since the preview.
    fn delete(&self) -> Result<(), DeletionError> {
        if is_already_forgotten(&self.machine.store, self.instance) {
            return Ok(());
        }
        Deletion {
            machine: &self.machine,
            runner: &self.runner as &dyn ComposeRunner,
            units: &self.units as &dyn UnitManager,
            processes: &SystemProcesses,
            cgroup_root: Path::new(SYSTEM_CGROUP_ROOT),
        }
        .delete(self.instance)
    }

    fn run_in_terminal(&self, arguments: &WorktreeRmArguments) -> Result<u8, ToolError> {
        let remains = match self.survey() {
            Ok(remains) => remains,
            Err(error) => return Ok(self.refuse_unexamined(&error)),
        };
        let sessions = self.sessions();
        write_stdout(&render_preview(self.instance, &remains, &sessions))?;
        if arguments.dry_run {
            return Ok(exit_code::SUCCESS);
        }
        if let Some(code) = self.refuse_in_use(arguments, &remains.in_folder, &sessions) {
            return Ok(code);
        }
        if !remains.is_empty() {
            let prompt = format!(
                "Delete what is left of {} and forget it? [y/N] ",
                self.instance.name
            );
            let policy = ConfirmationPolicy::from(arguments.yes);
            if let Some(code) = exit_code_unless_confirmed(COMMAND_NAME, policy, &prompt) {
                return Ok(code);
            }
        }
        self.delete_under_lock(arguments)
    }

    fn delete_under_lock(&self, arguments: &WorktreeRmArguments) -> Result<u8, ToolError> {
        let Some(_lock) = self.lock()? else {
            let busy = RemovalFailure::Busy(self.instance.path.clone());
            busy.announce();
            return Ok(busy.exit_code());
        };
        let in_folder = processes_in_folder(&SystemProcesses, self.instance);
        if let Some(code) = self.refuse_in_use(arguments, &in_folder, &self.sessions()) {
            return Ok(code);
        }
        match self.delete() {
            Ok(()) => {
                self.announce_removed();
                Ok(exit_code::SUCCESS)
            }
            Err(error) => {
                self.announce_kept(&error);
                Ok(exit_code::ERROR)
            }
        }
    }

    fn announce_removed(&self) {
        eprintln!(
            "ds: removed {}: its folder {} was already gone",
            self.instance.name,
            self.instance.path.display()
        );
    }

    fn announce_kept(&self, error: &DeletionError) {
        eprintln!(
            "ds: error: {}: {error}; it stays in the registry",
            self.instance.name
        );
    }

    fn refuse_unexamined(&self, error: &SurveyError) -> u8 {
        eprintln!(
            "ds: error: cannot tell what {} left behind ({error}); nothing was removed",
            self.instance.name
        );
        exit_code::ERROR
    }

    /// The exit code when a process or a session still uses the instance and
    /// `--force` was not given.
    fn refuse_in_use(
        &self,
        arguments: &WorktreeRmArguments,
        processes: &[ProcessSummary],
        sessions: &[SessionLease],
    ) -> Option<u8> {
        if arguments.force || (processes.is_empty() && sessions.is_empty()) {
            return None;
        }
        let options = if arguments.yes || can_ask() {
            "--force"
        } else {
            "--force --yes"
        };
        eprintln!(
            "ds: error: {}",
            describe_use_needing(&self.instance.path, processes, sessions, options)
        );
        Some(exit_code::ERROR)
    }

    fn run_json(&self, arguments: &WorktreeRmArguments) -> Result<u8, ToolError> {
        let report = self.preview_report();
        if arguments.dry_run {
            write_stdout(&to_line(&report))?;
            return Ok(exit_code::SUCCESS);
        }
        let path = self.instance.path.clone();
        let is_expected = arguments
            .expect
            .as_ref()
            .is_none_or(|expected| *expected == report.digest);
        if !is_expected {
            return refuse_changed(&path);
        }
        if !report.removable {
            return refuse_blockers(&path, report.blockers);
        }
        self.remove_for_client(path)
    }

    fn remove_for_client(&self, path: PathBuf) -> Result<u8, ToolError> {
        let Some(_lock) = self.lock()? else {
            return print_failure(&RemovalFailure::Busy(path));
        };
        let in_folder = processes_in_folder(&SystemProcesses, self.instance);
        if !in_folder.is_empty() {
            let blockers = in_folder.iter().map(process_blocker).collect();
            return refuse_blockers(&path, blockers);
        }
        let sessions = self.sessions();
        if !sessions.is_empty() {
            return print_failure(&RemovalFailure::SessionsActive {
                path,
                sessions,
                requester: Requester::Terminal,
            });
        }
        match self.delete() {
            Ok(()) => {
                self.announce_removed();
                write_stdout(&removed_json(&path, false, Vec::new()))?;
                Ok(exit_code::SUCCESS)
            }
            Err(error) => self.report_kept(&path, error),
        }
    }

    fn report_kept(&self, path: &Path, error: DeletionError) -> Result<u8, ToolError> {
        match error {
            DeletionError::Changed => refuse_changed(path),
            DeletionError::App(source) => print_failure(&RemovalFailure::AppNotStopped {
                instance: self.instance.name.clone(),
                reason: source.to_string(),
            }),
            other => {
                self.announce_kept(&other);
                write_stdout(&failed_json(other.to_string()))?;
                Ok(exit_code::TOOL_FAILURE)
            }
        }
    }

    /// What `--dry-run --json` writes; a client is told `unexamined` rather
    /// than an empty list when Docker or systemd does not answer.
    fn preview_report(&self) -> PreviewReport {
        let remains = self.survey();
        if let Err(error) = &remains {
            eprintln!("ds: warning: {error}");
        }
        let state_directory = self.machine.paths.state_directory();
        let records = session_records::live(state_directory, &is_session_alive);
        let mut blockers: Vec<Blocker> = self
            .sessions()
            .iter()
            .map(|lease| session_blocker(lease, &records))
            .collect();
        let left_running: Vec<ReportedProcess> = remains
            .iter()
            .flat_map(|remains| &remains.in_folder)
            .map(ReportedProcess::from)
            .collect();
        blockers.extend(
            remains
                .iter()
                .flat_map(|remains| &remains.in_folder)
                .map(process_blocker),
        );
        if remains.is_err() {
            blockers.push(Blocker::Unexamined);
        }
        let databases: Vec<SharedDatabase> = databases_of(self.instance)
            .into_iter()
            .map(SharedDatabase::from)
            .collect();
        let will_stop: Vec<ReportedProcess> = remains
            .iter()
            .flat_map(|remains| &remains.processes)
            .map(ReportedProcess::from)
            .collect();
        let remains = remains.ok().map(RemainsReport::from);
        let digest = digest_of_gone(
            &self.instance.path,
            &self.instance.name,
            remains.as_ref(),
            &will_stop,
            &databases,
        );
        PreviewReport {
            version: REPORT_VERSION,
            path: self.instance.path.display().to_string(),
            folder: FolderState::Missing,
            instance: Some(self.instance.name.clone()),
            branch: None,
            removable: blockers.is_empty(),
            blockers,
            digest,
            will_stop,
            left_running,
            deletes_ignored_files: false,
            shared_databases: databases,
            remains,
            empty_folders: None,
            kept: None,
        }
    }
}

fn process_blocker(process: &ProcessSummary) -> Blocker {
    Blocker::Process {
        pid: process.pid,
        comm: process.comm.clone(),
    }
}

fn print_failure(failure: &RemovalFailure) -> Result<u8, ToolError> {
    failure.announce();
    let (line, code) = report_of_failure(failure);
    write_stdout(&line)?;
    Ok(code)
}

fn refuse_changed(path: &Path) -> Result<u8, ToolError> {
    eprintln!(
        "ds: error: {} is not what was previewed; nothing was removed",
        path.display()
    );
    write_stdout(&refusal_changed(path))?;
    Ok(exit_code::ERROR)
}

fn refuse_blockers(path: &Path, blockers: Vec<Blocker>) -> Result<u8, ToolError> {
    for blocker in &blockers {
        eprintln!(
            "ds: {} cannot be removed: {}",
            path.display(),
            blocker.describe()
        );
    }
    write_stdout(&refusal_of_blockers(path, blockers))?;
    Ok(exit_code::ERROR)
}

fn render_preview(
    instance: &InstanceRecord,
    remains: &Remains,
    sessions: &[SessionLease],
) -> String {
    let mut users: Vec<String> = remains.in_folder.iter().map(ToString::to_string).collect();
    if !sessions.is_empty() {
        users.push(join_descriptions(sessions));
    }
    let in_use = if users.is_empty() {
        String::new()
    } else {
        format!(
            "In use (blocks removal without --force): {}\n",
            users.join(", ")
        )
    };
    format!(
        "worktree:             {} (folder missing)\n{}{in_use}",
        instance.path.display(),
        render_remains(instance, remains),
    )
}

/// The lines that say what deleting the instance deletes.
pub(super) fn render_remains(instance: &InstanceRecord, remains: &Remains) -> String {
    let databases: Vec<String> = remains.databases.iter().map(ToString::to_string).collect();
    let processes: Vec<String> = remains.processes.iter().map(ToString::to_string).collect();
    format!(
        "instance:             {}\ncontainers:           {}\nvolumes:              {}\nshared databases:     {}\napp:                  {}\nprocesses:            {}\n",
        instance.name,
        listed_or_none(&remains.containers),
        listed_or_none(&remains.volumes),
        listed_or_none(&databases),
        remains.app.map_or(NOTHING, |app| app.word()),
        listed_or_none(&processes),
    )
}

fn listed_or_none(names: &[String]) -> String {
    if names.is_empty() {
        return NOTHING.to_owned();
    }
    names.join(", ")
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::commands::gone_instance::testing::record;
    use crate::commands::gone_instance::{AppRemain, RemainingDatabase};

    #[test]
    fn should_list_what_is_left_and_say_none_for_the_rest() {
        let remains = Remains {
            volumes: vec!["a-1_data".to_owned(), "a-1_cache".to_owned()],
            databases: vec![RemainingDatabase {
                server: "devslot-postgres-17".to_owned(),
                database: "a_1".to_owned(),
            }],
            app: Some(AppRemain::Failed),
            processes: vec![ProcessSummary {
                pid: 4100,
                comm: "worker".to_owned(),
            }],
            ..Remains::default()
        };

        let preview = render_preview(&record(Path::new("/gone/a"), "a-1", 20050), &remains, &[]);

        assert_eq!(
            preview,
            "worktree:             /gone/a (folder missing)\n\
             instance:             a-1\n\
             containers:           none\n\
             volumes:              a-1_data, a-1_cache\n\
             shared databases:     a_1 on devslot-postgres-17\n\
             app:                  failed\n\
             processes:            4100 (worker)\n"
        );
    }
}
