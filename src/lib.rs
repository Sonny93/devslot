//! devslot: run several instances of the same dev stack on one machine.
//!
//! Phase 1 holds the port discovery engine and the read-only `ds doctor`;
//! phase 2 adds the registry, port allocation, `ds env`, `ds info` and `ds run`;
//! phase 3 adds the `.env` block writer and `ds up`, `ds down`, `ds reset`,
//! `ds rm`, `ds prune` and `ds ensure`;
//! phase 4 adds `ds ls`, the `ds hook` commands and the Claude Code plugin.
#![warn(missing_docs)]

pub mod allocation;
pub mod analysis;
pub mod app_status;
pub mod app_unit;
pub mod auto_scope;
pub mod block_entries;
pub mod branch;
pub mod checkout;
pub mod checks;
pub mod cli;
pub mod commands;
pub mod compose;
pub mod deadline;
pub mod describe_prompts;
pub mod discovery;
pub mod docker;
pub mod effective_port;
pub mod ensure_cache;
pub mod env_sync;
pub mod environment;
pub mod error;
pub mod git_remote;
mod git_status;
pub mod git_worktree;
pub mod glob_match;
pub mod global_config;
pub mod host_label;
pub mod instance_name;
pub mod instance_processes;
pub mod instance_sessions;
pub mod inventory;
pub mod kept_worktrees;
pub mod last_landing;
pub mod paths;
pub mod port_check;
pub mod port_probe;
pub mod port_range;
pub mod process;
pub mod project;
pub mod project_config;
pub mod project_definition;
pub mod project_setup;
pub mod references;
pub mod registration;
pub mod registry;
pub mod report;
pub mod require_scope;
pub mod reserved_names;
pub mod reset_plan;
pub mod service_images;
pub mod services_state;
pub mod session_leases;
pub mod session_records;
pub mod shared;
pub mod shell_quote;
#[cfg(test)]
pub(crate) mod test_executable;
pub mod tunneler;
pub mod ui_server;
pub mod ui_setting;
pub mod ui_unit;
pub mod worktree_activity;
pub mod worktree_guard;
pub mod worktree_identity;
pub mod worktree_lock;
pub mod worktree_note;
pub mod worktree_require_override;

use std::process::ExitCode;

use clap::Parser;

use cli::args::{Cli, Command, SharedAction, WorktreeAction};
use cli::exit_code;
use commands::describe::run_describe;
use commands::doctor::run_doctor_command;
use commands::down::run_down;
use commands::ensure::run_ensure;
use commands::env::run_env;
use commands::hook::run_hook;
use commands::info::run_info;
use commands::init::run_init;
use commands::internal::run_internal;
use commands::logs::run_logs;
use commands::ls::run_ls;
use commands::prune::run_prune;
use commands::reset::run_reset;
use commands::restart::run_restart;
use commands::rm::run_rm;
use commands::run::run_command;
use commands::shared::{run_psql, run_shared_reset, run_shared_restart};
use commands::ui::run_ui;
use commands::up::run_up;
use commands::worktree_add::run_worktree_add;
use commands::worktree_land::run_worktree_land;
use commands::worktree_rm::run_worktree_rm;
use error::ToolError;

/// Parses the command line, runs the command and returns the exit code.
pub fn run() -> ExitCode {
    let cli = Cli::parse();
    match execute(&cli) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("ds: error: {error}");
            ExitCode::from(exit_code::TOOL_FAILURE)
        }
    }
}

fn execute(cli: &Cli) -> Result<u8, ToolError> {
    match &cli.command {
        Command::Describe(arguments) => run_describe(arguments),
        Command::Doctor(arguments) => run_doctor_command(cli.color, arguments.json),
        Command::Down(arguments) => run_down(arguments),
        Command::Ensure => run_ensure(cli.color),
        Command::Env(arguments) => run_env(arguments.format),
        Command::Hook(arguments) => Ok(run_hook(arguments.event)),
        Command::Info(arguments) => run_info(arguments.json),
        Command::Init(arguments) => run_init(arguments),
        Command::Internal(arguments) => run_internal(&arguments.action),
        Command::Logs(arguments) => run_logs(arguments),
        Command::Restart(arguments) => run_restart(cli.color, arguments),
        Command::Ls(arguments) => run_ls(arguments),
        Command::Prune(arguments) => run_prune(arguments.yes.into()),
        Command::Psql(arguments) => run_psql(arguments.service.as_deref()),
        Command::Shared(arguments) => match &arguments.action {
            SharedAction::Restart(restart) => run_shared_restart(&restart.server),
            SharedAction::Reset(reset) => run_shared_reset(&reset.server, reset.yes.into()),
        },
        Command::Reset(arguments) => run_reset(arguments.service.as_deref()),
        Command::Rm(arguments) => run_rm(arguments.yes.into()),
        Command::Run(arguments) => run_command(&arguments.command, cli.color),
        Command::Ui(arguments) => run_ui(arguments.action),
        Command::Up(arguments) => run_up(cli.color, arguments),
        Command::Worktree(arguments) => match &arguments.action {
            WorktreeAction::Add(add) => run_worktree_add(add),
            WorktreeAction::Land(land) => run_worktree_land(land),
            WorktreeAction::Rm(rm) => run_worktree_rm(rm),
        },
    }
}
