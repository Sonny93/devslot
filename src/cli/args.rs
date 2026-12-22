//! The command line, as `clap` reads it.

use std::ffi::OsString;

use clap::{Args, Parser, Subcommand, ValueEnum};

use super::exit_code::{
    describe_describe_exit_codes, describe_doctor_exit_codes, describe_down_exit_codes,
    describe_ensure_exit_codes, describe_env_exit_codes, describe_exit_codes,
    describe_hook_exit_codes, describe_info_exit_codes, describe_init_exit_codes,
    describe_logs_exit_codes, describe_ls_exit_codes, describe_prune_exit_codes,
    describe_reset_exit_codes, describe_restart_exit_codes, describe_rm_exit_codes,
    describe_run_exit_codes, describe_ui_exit_codes, describe_up_exit_codes,
    describe_worktree_add_exit_codes, describe_worktree_land_exit_codes,
    describe_worktree_rm_exit_codes,
};
use super::style::ColorChoice;

const NO_COLOR_HELP: &str =
    "  NO_COLOR         Disable color (also off when TERM=dumb or stdout is not a terminal)";
const DOCKER_HELP: &str = "  DEVSLOT_DOCKER   The docker program to run instead of `docker`";
const XDG_HELP: &str = "  XDG_CONFIG_HOME  Where devslot/config.toml lives, default ~/.config
  XDG_STATE_HOME   Where devslot/registry.toml lives, default ~/.local/state";

const RUN_KEY_HELP: &str = "The run key of devslot.toml takes a fresh checkout to the ready app (preparation, then server) and can be replayed without losing data. ds up leaves a running app as it is; ds restart replays run from the start.";

fn help_with(codes: &str, environment_lines: &[&str]) -> String {
    format!(
        "Exit codes:\n{codes}\n\nEnvironment:\n{}",
        environment_lines.join("\n")
    )
}

fn top_level_help() -> String {
    help_with(
        &describe_exit_codes(),
        &[NO_COLOR_HELP, DOCKER_HELP, XDG_HELP],
    )
}

fn doctor_help() -> String {
    help_with(
        &describe_doctor_exit_codes(),
        &[NO_COLOR_HELP, DOCKER_HELP, XDG_HELP],
    )
}

fn env_help() -> String {
    format!(
        "Values from [env] in devslot.toml are not printed (the file is committed, so the output could run code under eval); ds run passes them to the command. Values from devslot.local.toml are printed.\n\n{}",
        help_with(&describe_env_exit_codes(), &[XDG_HELP])
    )
}

fn info_help() -> String {
    help_with(&describe_info_exit_codes(), &[XDG_HELP])
}

fn run_help() -> String {
    help_with(
        &describe_run_exit_codes(),
        &[NO_COLOR_HELP, DOCKER_HELP, XDG_HELP],
    )
}

fn up_help() -> String {
    format!(
        "{RUN_KEY_HELP}\n\n{}",
        help_with(
            &describe_up_exit_codes(),
            &[NO_COLOR_HELP, DOCKER_HELP, XDG_HELP],
        )
    )
}

fn ensure_help() -> String {
    help_with(
        &describe_ensure_exit_codes(),
        &[NO_COLOR_HELP, DOCKER_HELP, XDG_HELP],
    )
}

fn restart_help() -> String {
    format!(
        "{RUN_KEY_HELP}\n\n{}",
        help_with(
            &describe_restart_exit_codes(),
            &[NO_COLOR_HELP, DOCKER_HELP, XDG_HELP],
        )
    )
}

fn logs_help() -> String {
    help_with(&describe_logs_exit_codes(), &[XDG_HELP])
}

fn down_help() -> String {
    help_with(&describe_down_exit_codes(), &[DOCKER_HELP, XDG_HELP])
}

fn reset_help() -> String {
    help_with(&describe_reset_exit_codes(), &[DOCKER_HELP, XDG_HELP])
}

fn ls_help() -> String {
    help_with(&describe_ls_exit_codes(), &[DOCKER_HELP, XDG_HELP])
}

fn ui_help() -> String {
    help_with(&describe_ui_exit_codes(), &[DOCKER_HELP, XDG_HELP])
}

fn init_help() -> String {
    help_with(&describe_init_exit_codes(), &[])
}

fn describe_help() -> String {
    help_with(&describe_describe_exit_codes(), &[XDG_HELP])
}

fn hook_help() -> String {
    help_with(&describe_hook_exit_codes(), &[DOCKER_HELP, XDG_HELP])
}

fn rm_help() -> String {
    help_with(&describe_rm_exit_codes(), &[DOCKER_HELP, XDG_HELP])
}

fn prune_help() -> String {
    help_with(&describe_prune_exit_codes(), &[DOCKER_HELP, XDG_HELP])
}

fn worktree_add_help() -> String {
    help_with(&describe_worktree_add_exit_codes(), &[XDG_HELP])
}

fn worktree_land_help() -> String {
    help_with(&describe_worktree_land_exit_codes(), &[])
}

fn worktree_rm_help() -> String {
    help_with(&describe_worktree_rm_exit_codes(), &[DOCKER_HELP, XDG_HELP])
}

/// The `ds` command line.
#[derive(Debug, Parser)]
#[command(name = "ds", version, about = "Run several instances of the same dev stack on one machine", after_help = top_level_help())]
pub struct Cli {
    /// When to color the output.
    #[arg(long, global = true, value_enum, default_value_t = ColorChoice::Auto)]
    pub color: ColorChoice,

    /// The command to run.
    #[command(subcommand)]
    pub command: Command,
}

/// The commands of `ds`.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Review the project without starting or writing anything
    #[command(after_help = doctor_help())]
    Doctor(DoctorArguments),
    /// Create the devslot.toml of a repository that has none
    #[command(after_help = init_help())]
    Init(InitArguments),
    /// Write or show what this checkout's worktree is for: a one-line description and its ticket link
    #[command(after_help = describe_help())]
    Describe(DescribeArguments),
    /// Stop the processes and the services of this checkout's instance, keeping its data
    #[command(after_help = down_help())]
    Down(DownArguments),
    /// Register this checkout and write its .env block if needed, without starting anything
    #[command(after_help = ensure_help())]
    Ensure,
    /// Print the environment of this checkout's instance
    #[command(after_help = env_help())]
    Env(EnvArguments),
    /// Show the name, slot, ports and services state of this checkout's instance
    #[command(after_help = info_help())]
    Info(InfoArguments),
    /// Run a Claude Code hook (called by the devslot plugin, not by hand)
    #[command(hide = true, after_help = hook_help())]
    Hook(HookArguments),
    /// List every instance of this machine with its ports and whether its services run, then every project with its worktrees, clones and leftovers
    #[command(after_help = ls_help())]
    Ls(LsArguments),
    /// Delete the containers and volumes of gone checkouts and forget them
    #[command(after_help = prune_help())]
    Prune(ConfirmationArguments),
    /// Open psql on this checkout's database on a shared server
    Psql(PsqlArguments),
    /// Look after the shared servers of this machine
    Shared(SharedArguments),
    /// Delete the data of this checkout's instance (or of one service), start the services again, and the app when it ran
    #[command(after_help = reset_help())]
    Reset(ResetArguments),
    /// Delete the instance's data, remove the .env block and opt the checkout out
    #[command(after_help = rm_help())]
    Rm(ConfirmationArguments),
    /// Stop the app of this checkout's instance and start it again with the current config
    #[command(after_help = restart_help())]
    Restart(InstanceArguments),
    /// Print the output of the app of this checkout's instance
    #[command(after_help = logs_help())]
    Logs(LogsArguments),
    /// Run a command devslot starts for itself (called by systemd, not by hand)
    #[command(hide = true)]
    Internal(InternalArguments),
    /// Start, stop or look at the local web interface of this machine
    #[command(after_help = ui_help())]
    Ui(UiArguments),
    /// Register this checkout if needed and run a command with the instance environment
    #[command(after_help = run_help())]
    Run(RunArguments),
    /// Register this checkout if needed, start its services, then start the run key in the background (unless --no-run)
    #[command(after_help = up_help())]
    Up(UpArguments),
    /// Manage the linked worktrees of this repository
    Worktree(WorktreeArguments),
}

/// The arguments of `ds psql`.
#[derive(Debug, Args)]
pub struct PsqlArguments {
    /// The compose service whose database to open; the only one when omitted
    #[arg(value_name = "SERVICE")]
    pub service: Option<String>,
}

/// The arguments of `ds shared`.
#[derive(Debug, Args)]
pub struct SharedArguments {
    /// What to do with a shared server
    #[command(subcommand)]
    pub action: SharedAction,
}

/// The actions of `ds shared`.
#[derive(Debug, Subcommand)]
pub enum SharedAction {
    /// Restart the container of a shared server
    Restart(SharedServerArguments),
    /// Empty the databases of every instance on a shared server
    Reset(SharedResetArguments),
}

/// The server a `ds shared` action names.
#[derive(Debug, Args)]
pub struct SharedServerArguments {
    /// The name of the server, as `ds ls` lists it
    #[arg(value_name = "SERVER", value_parser = parse_server_name)]
    pub server: String,
}

/// The arguments of `ds shared reset`.
#[derive(Debug, Args)]
pub struct SharedResetArguments {
    /// The name of the server, as `ds ls` lists it
    #[arg(value_name = "SERVER", value_parser = parse_server_name)]
    pub server: String,
    /// Do not ask for confirmation
    #[arg(long)]
    pub yes: bool,
}

fn parse_server_name(value: &str) -> Result<String, String> {
    if crate::shared::model::is_valid_server_name(value) {
        return Ok(value.to_owned());
    }
    Err("a server name is lowercase letters, digits and dashes, as ds ls lists it".to_owned())
}

/// The arguments of `ds worktree`.
#[derive(Debug, Args)]
pub struct WorktreeArguments {
    /// What to do with a worktree
    #[command(subcommand)]
    pub action: WorktreeAction,
}

/// The actions of `ds worktree`.
#[derive(Debug, Subcommand)]
pub enum WorktreeAction {
    /// Create a worktree on a branch of the same name, started from a chosen branch
    #[command(after_help = worktree_add_help())]
    Add(WorktreeAddArguments),
    /// Fast-forward the base branch, checked out or not, onto this worktree's branch
    #[command(after_help = worktree_land_help())]
    Land(WorktreeLandArguments),
    /// Stop the processes of a worktree's instance, delete its data and remove the worktree (or forget an instance whose folder is gone)
    #[command(after_help = worktree_rm_help())]
    Rm(WorktreeRmArguments),
}

/// The arguments of `ds worktree add`.
#[derive(Debug, Args)]
pub struct WorktreeAddArguments {
    /// The name of the worktree and of its branch
    #[arg(value_name = "NAME")]
    pub name: String,
    /// The branch a new branch starts from, local or already fetched (origin/x), recorded as the base; default the branch of the main checkout
    #[arg(long, value_name = "BRANCH")]
    pub from: Option<String>,
    /// The local branch to record as the base ds worktree land advances, when it is not the starting branch
    #[arg(long, value_name = "BRANCH")]
    pub base: Option<String>,
}

/// The arguments of `ds worktree land`.
#[derive(Debug, Args)]
pub struct WorktreeLandArguments {
    /// The branch to fast-forward, default the base recorded when the worktree was created
    #[arg(long, value_name = "BRANCH")]
    pub onto: Option<String>,
}

/// The arguments of `ds worktree rm`.
#[derive(Debug, Args)]
#[allow(clippy::struct_excessive_bools)]
pub struct WorktreeRmArguments {
    /// A worktree name of this repository, or a path (it holds `/` or starts with `.`)
    #[arg(value_name = "NAME_OR_PATH", required_unless_present_any = ["instance", "id"])]
    pub target: Option<String>,
    /// The instance whose worktree to remove, by name (see ds ls), from any folder; never forced
    #[arg(long, value_name = "NAME", value_parser = parse_instance_name, conflicts_with_all = ["target", "force"])]
    pub instance: Option<String>,
    /// The folder to remove, by its identifier in ds ls --json (projects[].checkouts[].id): a worktree, or a leftover of the worktrees root
    #[arg(long, value_name = "ID", value_parser = parse_checkout_id, conflicts_with_all = ["target", "instance"])]
    pub id: Option<String>,
    /// Do not ask for confirmation
    #[arg(long)]
    pub yes: bool,
    /// Remove the worktree even with uncommitted changes, commits found nowhere else, or processes of another session or program running in it; with --id, delete a leftover that holds files, never one a program or a session uses
    #[arg(long, conflicts_with_all = ["json", "dry_run"])]
    pub force: bool,
    /// Show what would be lost and change nothing
    #[arg(long, conflicts_with = "expect")]
    pub dry_run: bool,
    /// Write one JSON object on stdout (the human text goes to stderr); needs --yes or --dry-run, and is never forced
    #[arg(long)]
    pub json: bool,
    /// Refuse unless the preview still has this digest (the `digest` of --dry-run --json)
    #[arg(long, value_name = "DIGEST", requires = "json", value_parser = parse_digest)]
    pub expect: Option<String>,
}

const DIGEST_LENGTH: usize = 16;

const CHECKOUT_ID_LENGTH: usize = 16;

fn parse_checkout_id(value: &str) -> Result<String, String> {
    let is_id = value.len() == CHECKOUT_ID_LENGTH
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if is_id {
        return Ok(value.to_owned());
    }
    Err(format!(
        "an identifier is {CHECKOUT_ID_LENGTH} hexadecimal characters, as printed by ds ls --json"
    ))
}

fn parse_digest(value: &str) -> Result<String, String> {
    if value.len() == DIGEST_LENGTH && value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Ok(value.to_ascii_lowercase());
    }
    Err(format!(
        "a digest is {DIGEST_LENGTH} hexadecimal characters, as printed by --dry-run --json"
    ))
}

/// The arguments of `ds hook`.
#[derive(Debug, Args)]
pub struct HookArguments {
    /// The Claude Code event; the hook reads its JSON input on stdin
    #[command(subcommand)]
    pub event: HookEvent,
}

/// The Claude Code events `ds hook` answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Subcommand)]
pub enum HookEvent {
    /// Create the git worktree of a session, register it and print its path
    WorktreeCreate,
    /// Stop the instance's processes, remove the session's worktree, delete its data, then its branch when merged
    WorktreeRemove,
    /// Deny `ds rm`, `ds prune`, `ds worktree rm` and every `ds hook` command, and make sure the checkout is registered
    PreToolUse,
    /// Tell the agent which instance its checkout is
    SessionStart,
    /// Block the end of a turn once, in a registered worktree with no description, until ds describe ran
    Stop,
}

/// The options of `ds init`.
#[derive(Debug, Args)]
pub struct InitArguments {
    /// The command that takes a fresh checkout to the ready app, written as the run key
    #[arg(long, value_name = "COMMAND")]
    pub run: Option<String>,
    /// The port variable of the web app, written in [ports] extra and [web] port
    #[arg(long, value_name = "VARIABLE")]
    pub web_port: Option<String>,
}

/// The arguments of `ds describe`.
#[derive(Debug, Args)]
pub struct DescribeArguments {
    /// What the worktree does, on one line of 200 characters at most; it replaces the one stored
    pub text: Option<String>,
    /// The https link of the ticket of the work
    #[arg(long, value_name = "URL")]
    pub ticket: Option<String>,
    /// Remove the stored ticket link
    #[arg(long, conflicts_with = "ticket")]
    pub clear_ticket: bool,
}

/// The arguments of `ds up`.
#[derive(Debug, Args)]
pub struct UpArguments {
    /// The instance to act on, by name, from any folder (default: the one of the current checkout)
    #[command(flatten)]
    pub target: InstanceArguments,
    /// Start the services only, without running the run key of devslot.toml
    #[arg(long)]
    pub no_run: bool,
    /// Return as soon as the app is started, without waiting for its web port
    #[arg(long)]
    pub no_wait: bool,
}

/// The arguments of `ds down`.
#[derive(Debug, Args)]
pub struct DownArguments {
    /// The instance to act on, by name, from any folder (default: the one of the current checkout)
    #[command(flatten)]
    pub target: InstanceArguments,
    /// Stop the app only: its processes and the services of the instance keep running
    #[arg(long)]
    pub app_only: bool,
}

/// The longest instance name `--instance` accepts.
pub const INSTANCE_NAME_MAX_LENGTH: usize = 255;

/// Which instance a command acts on.
#[derive(Debug, Args, Default, Clone)]
pub struct InstanceArguments {
    /// The name of a registered instance (see ds ls), to act on it from any folder instead of the current checkout
    #[arg(long, value_name = "NAME", value_parser = parse_instance_name)]
    pub instance: Option<String>,
}

/// Whether `name` can be an instance name: `[a-z0-9_-]{1,255}`.
pub fn is_valid_instance_name(name: &str) -> bool {
    (1..=INSTANCE_NAME_MAX_LENGTH).contains(&name.len())
        && name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
}

fn parse_instance_name(value: &str) -> Result<String, String> {
    if is_valid_instance_name(value) {
        return Ok(value.to_owned());
    }
    Err(format!(
        "an instance name has 1 to {INSTANCE_NAME_MAX_LENGTH} characters among a-z, 0-9, _ and -"
    ))
}

/// The arguments of `ds logs`.
#[derive(Debug, Args)]
pub struct LogsArguments {
    /// The instance to act on, by name, from any folder (default: the one of the current checkout)
    #[command(flatten)]
    pub target: InstanceArguments,
    /// Keep printing what the app writes
    #[arg(short, long)]
    pub follow: bool,
    /// How many of the last lines to print
    #[arg(short = 'n', long, value_name = "LINES")]
    pub lines: Option<u32>,
}

/// The arguments of `ds ui`.
#[derive(Debug, Args)]
pub struct UiArguments {
    /// What to do with the web interface
    #[command(subcommand)]
    pub action: UiAction,
}

/// What `ds ui` does.
#[derive(Debug, Clone, Copy, Subcommand)]
pub enum UiAction {
    /// Start the local server of the web interface and print its address
    Start,
    /// Stop the server (the actions it started keep running)
    Stop,
    /// Say whether the server runs, where, and what its actions do
    Status,
}

/// The arguments of `ds internal`.
#[derive(Debug, Args)]
pub struct InternalArguments {
    /// What to run
    #[command(subcommand)]
    pub action: InternalAction,
}

/// The commands devslot starts for itself.
#[derive(Debug, Subcommand)]
pub enum InternalAction {
    /// Run the `run` key of an instance inside its systemd unit
    LaunchApp {
        /// The name of the instance
        instance: String,
    },
    /// Serve the web interface on the loopback address (run by its systemd unit)
    UiServe,
    /// Retry refused removals and stop instances without a worktree (run by its systemd unit)
    Cleanup,
    /// Run one action of the web interface for an instance and keep its result
    UiAction {
        /// The label of the action, such as `start` or `stop-all`
        action: String,
        /// The name of the instance, or `checkout.<identifier>`
        instance: String,
        /// The digest a removal was confirmed with
        digest: Option<String>,
    },
}

/// The options of the commands that delete data after asking.
#[derive(Debug, Args)]
pub struct ConfirmationArguments {
    /// Do not ask for confirmation
    #[arg(long)]
    pub yes: bool,
}

/// The arguments of `ds reset`.
#[derive(Debug, Args)]
pub struct ResetArguments {
    /// The compose service to reset; every service when omitted
    #[arg(value_name = "SERVICE")]
    pub service: Option<String>,
}

/// How `ds env` prints the environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum EnvFormat {
    /// `export NAME='value'` lines, for `eval`.
    Sh,
    /// A JSON object.
    Json,
}

/// The options of `ds env`.
#[derive(Debug, Args)]
pub struct EnvArguments {
    /// The output format
    #[arg(long, value_enum, default_value_t = EnvFormat::Sh)]
    pub format: EnvFormat,
}

/// The options of `ds info`.
#[derive(Debug, Args)]
pub struct InfoArguments {
    /// Print the information as JSON, for agents and scripts
    #[arg(long)]
    pub json: bool,
}

/// The options of `ds ls`.
#[derive(Debug, Args)]
pub struct LsArguments {
    /// Print the information as JSON, for agents and scripts
    #[arg(long)]
    pub json: bool,
    /// In the text output, also name the repositories that have nothing to show
    #[arg(long)]
    pub all: bool,
}

/// The arguments of `ds run`.
#[derive(Debug, Args)]
pub struct RunArguments {
    /// The program and its arguments, after `--`. Run directly, never through a shell
    #[arg(last = true, required = true, value_name = "COMMAND")]
    pub command: Vec<OsString>,
}

/// The options of `ds doctor`.
#[derive(Debug, Args)]
pub struct DoctorArguments {
    /// Print the report as JSON, for agents and scripts
    #[arg(long)]
    pub json: bool,
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;

    #[test]
    fn should_parse_doctor_with_json_when_the_flag_is_given() {
        let cli = Cli::try_parse_from(["ds", "doctor", "--json"]).unwrap();

        assert!(matches!(
            cli.command,
            Command::Doctor(DoctorArguments { json: true })
        ));
    }

    #[test]
    fn should_parse_the_command_after_the_double_dash_when_running() {
        let cli = Cli::try_parse_from(["ds", "run", "--", "just", "dev", "--flag"]).unwrap();

        let Command::Run(arguments) = cli.command else {
            panic!("expected run");
        };
        assert_eq!(
            arguments.command,
            ["just", "dev", "--flag"].map(OsString::from)
        );
    }

    #[test]
    fn should_reject_run_when_no_command_is_given() {
        assert!(Cli::try_parse_from(["ds", "run"]).is_err());
        assert!(Cli::try_parse_from(["ds", "run", "--"]).is_err());
    }

    #[test]
    fn should_reject_run_when_the_command_is_not_after_the_double_dash() {
        assert!(Cli::try_parse_from(["ds", "run", "just"]).is_err());
    }

    #[test]
    fn should_default_env_to_the_shell_format_when_none_is_given() {
        let cli = Cli::try_parse_from(["ds", "env"]).unwrap();

        assert!(matches!(
            cli.command,
            Command::Env(EnvArguments {
                format: EnvFormat::Sh
            })
        ));
    }

    #[test]
    fn should_parse_env_json_when_the_format_is_given() {
        let cli = Cli::try_parse_from(["ds", "env", "--format", "json"]).unwrap();

        assert!(matches!(
            cli.command,
            Command::Env(EnvArguments {
                format: EnvFormat::Json
            })
        ));
    }

    #[test]
    fn should_parse_info_json_when_the_flag_is_given() {
        let cli = Cli::try_parse_from(["ds", "info", "--json"]).unwrap();

        assert!(matches!(
            cli.command,
            Command::Info(InfoArguments { json: true })
        ));
    }

    #[test]
    fn should_parse_ls_with_json_when_the_flag_is_given() {
        let cli = Cli::try_parse_from(["ds", "ls", "--json"]).unwrap();

        assert!(matches!(
            cli.command,
            Command::Ls(LsArguments {
                json: true,
                all: false
            })
        ));
    }

    #[test]
    fn should_parse_each_hook_event_when_it_is_named() {
        let events = [
            ("worktree-create", HookEvent::WorktreeCreate),
            ("worktree-remove", HookEvent::WorktreeRemove),
            ("pre-tool-use", HookEvent::PreToolUse),
            ("session-start", HookEvent::SessionStart),
            ("stop", HookEvent::Stop),
        ];
        for (name, event) in events {
            let cli = Cli::try_parse_from(["ds", "hook", name]).unwrap();

            let Command::Hook(arguments) = cli.command else {
                panic!("expected hook");
            };
            assert_eq!(arguments.event, event);
        }
    }

    #[test]
    fn should_reject_a_hook_when_the_event_is_unknown_or_missing() {
        assert!(Cli::try_parse_from(["ds", "hook"]).is_err());
        assert!(Cli::try_parse_from(["ds", "hook", "unknown"]).is_err());
    }

    #[test]
    fn should_parse_rm_with_yes_when_the_flag_is_given() {
        let cli = Cli::try_parse_from(["ds", "rm", "--yes"]).unwrap();

        assert!(matches!(
            cli.command,
            Command::Rm(ConfirmationArguments { yes: true })
        ));
    }

    #[test]
    fn should_ask_by_default_when_prune_has_no_flag() {
        let cli = Cli::try_parse_from(["ds", "prune"]).unwrap();

        assert!(matches!(
            cli.command,
            Command::Prune(ConfirmationArguments { yes: false })
        ));
    }

    #[test]
    fn should_parse_the_service_when_reset_names_one() {
        let cli = Cli::try_parse_from(["ds", "reset", "postgres"]).unwrap();

        let Command::Reset(arguments) = cli.command else {
            panic!("expected reset");
        };
        assert_eq!(arguments.service.as_deref(), Some("postgres"));
    }

    #[test]
    fn should_reset_everything_when_no_service_is_named() {
        let cli = Cli::try_parse_from(["ds", "reset"]).unwrap();

        assert!(matches!(
            cli.command,
            Command::Reset(ResetArguments { service: None })
        ));
    }

    #[test]
    fn should_parse_worktree_rm_with_its_flags() {
        let cli =
            Cli::try_parse_from(["ds", "worktree", "rm", "feat", "--yes", "--force"]).unwrap();

        let Command::Worktree(WorktreeArguments {
            action: WorktreeAction::Rm(arguments),
        }) = cli.command
        else {
            panic!("expected worktree rm");
        };
        assert_eq!(arguments.target.as_deref(), Some("feat"));
        assert!(arguments.yes);
        assert!(arguments.force);
    }

    #[test]
    fn should_ask_and_refuse_force_by_default_when_worktree_rm_has_no_flag() {
        let cli = Cli::try_parse_from(["ds", "worktree", "rm", "./x"]).unwrap();

        let Command::Worktree(WorktreeArguments {
            action: WorktreeAction::Rm(arguments),
        }) = cli.command
        else {
            panic!("expected worktree rm");
        };
        assert!(!arguments.yes);
        assert!(!arguments.force);
    }

    #[test]
    fn should_parse_worktree_land_with_and_without_onto() {
        let plain = Cli::try_parse_from(["ds", "worktree", "land"]).unwrap();
        let explicit =
            Cli::try_parse_from(["ds", "worktree", "land", "--onto", "develop"]).unwrap();

        let (
            Command::Worktree(WorktreeArguments {
                action: WorktreeAction::Land(plain),
            }),
            Command::Worktree(WorktreeArguments {
                action: WorktreeAction::Land(explicit),
            }),
        ) = (plain.command, explicit.command)
        else {
            panic!("expected worktree land");
        };
        assert_eq!(plain.onto, None);
        assert_eq!(explicit.onto.as_deref(), Some("develop"));
    }

    #[test]
    fn should_parse_worktree_add_with_its_start_and_base() {
        let parsed = Cli::try_parse_from([
            "ds", "worktree", "add", "feature", "--from", "lot/x", "--base", "develop",
        ])
        .unwrap();

        let Command::Worktree(WorktreeArguments {
            action: WorktreeAction::Add(arguments),
        }) = parsed.command
        else {
            panic!("expected worktree add");
        };
        assert_eq!(arguments.name, "feature");
        assert_eq!(arguments.from.as_deref(), Some("lot/x"));
        assert_eq!(arguments.base.as_deref(), Some("develop"));
    }

    #[test]
    fn should_reject_worktree_without_an_action_or_rm_without_a_target() {
        assert!(Cli::try_parse_from(["ds", "worktree"]).is_err());
        assert!(Cli::try_parse_from(["ds", "worktree", "rm"]).is_err());
        assert!(Cli::try_parse_from(["ds", "worktree", "remove", "x"]).is_err());
    }

    #[test]
    fn should_parse_the_commands_without_arguments() {
        for name in ["up", "down", "ensure"] {
            assert!(Cli::try_parse_from(["ds", name]).is_ok(), "{name}");
        }
    }

    #[test]
    fn should_reject_the_command_line_when_the_command_is_unknown() {
        assert!(Cli::try_parse_from(["ds", "nothing"]).is_err());
    }

    #[test]
    fn should_accept_color_after_the_subcommand_when_it_is_global() {
        let cli = Cli::try_parse_from(["ds", "doctor", "--color", "never"]).unwrap();

        assert_eq!(cli.color, ColorChoice::Never);
    }
}
