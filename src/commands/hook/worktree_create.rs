//! `ds hook worktree-create`: creates the git worktree of a Claude Code
//! session in the worktrees folder, registers it, and prints its path as the
//! only line on stdout. Claude Code's own worktree creation is replaced by this
//! hook, so everything else goes to stderr.

use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;

use super::failure::HookFailure;
use super::input::{INPUT_TIMEOUT, read_input_within};
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::commands::machine::Machine;
use crate::commands::worktree_creation::{
    WORKTREE_CREATE_BUDGET, create_worktree, register_worktree, validate_name,
};
use crate::deadline::Deadline;
use crate::error::ToolError;
use crate::global_config::GlobalConfig;

#[derive(Debug, Deserialize)]
struct WorktreeCreateInput {
    cwd: PathBuf,
    name: String,
}

/// Reads the hook input from stdin, creates the worktree and prints its path.
/// The whole run has [`WORKTREE_CREATE_BUDGET`]; registration is optional and
/// gives way to printing the path.
pub fn run_worktree_create() -> Result<u8, HookFailure> {
    let deadline = Deadline::starting_now(WORKTREE_CREATE_BUDGET);
    let input_timeout = deadline.clamp(INPUT_TIMEOUT).unwrap_or(Duration::ZERO);
    let input: WorktreeCreateInput = read_input_within(std::io::stdin(), input_timeout)?;
    validate_name(&input.name)?;
    let machine = Machine::from_process()?;
    let global = GlobalConfig::load(&machine.paths.config_file).map_err(ToolError::from)?;
    let path = create_worktree(&input.cwd, &input.name, (&machine, &global), deadline)?;
    register_worktree(&path, (&machine, &global), deadline);
    write_stdout(&format!("{}\n", path.display()))?;
    Ok(exit_code::SUCCESS)
}
