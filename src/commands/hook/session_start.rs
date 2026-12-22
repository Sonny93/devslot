//! `ds hook session-start`: tells the agent which instance its checkout is,
//! when it is registered, and whether the worktree guard is on for it. No
//! Docker call: the state of the services is left to `ds info`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use super::failure::HookFailure;
use super::input::read_input;
use super::setup_line::setup_line_of;
use crate::checkout::Checkout;
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::cli::render::render_registered_info_unchecked;
use crate::commands::info::describe_registered;
use crate::commands::machine::Machine;
use crate::deadline::Deadline;
use crate::git_worktree::list_worktrees;
use crate::global_config::{GlobalConfig, home_from_environment};
use crate::instance_processes::{claude_pid_from_environment, current_session, is_session_alive};
use crate::kept_worktrees;
use crate::project_config::ProjectConfig;
use crate::registry::record::Registry;
use crate::report::RegisteredInfo;
use crate::services_state::ServicesState;
use crate::session_records::{self, SessionRecord};
use crate::tunneler::{TunnelerHost, TunnelerSetting};
use crate::worktree_guard::{GuardStatus, guard_status};

const GUARD_BUDGET: Duration = Duration::from_secs(5);
const BUILD_COMMIT: &str = match option_env!("DEVSLOT_BUILD_COMMIT") {
    Some(commit) => commit,
    None => "",
};
const BUILD_KIND: &str = match option_env!("DEVSLOT_BUILD_KIND") {
    Some(kind) => kind,
    None => "",
};
const PLUGIN_ROOT_VARIABLE: &str = "CLAUDE_PLUGIN_ROOT";
const SHORT_COMMIT_LENGTH: usize = 12;
const FULL_COMMIT_LENGTH: usize = 40;

pub(super) const GUIDANCE: &str = "Use ds info --json for ports and URLs (open app_url when it has one; when you give the user a URL of this instance, also give the tunneler command and link that ds info --json gives, when it has them: they open the instance from the user's computer); ds up starts the services, then the app in the background as a systemd unit, and returns (it waits for the web port, up to 60 s: give Bash an explicit timeout of 240000 ms; exit 6 means the app failed to start and the last log lines follow); ds up --no-run starts the services only; run (devslot.toml) takes a fresh checkout to the ready app (dependencies, migrations, seed, then the server) and can be replayed without losing data: start with ds up, not with these steps by hand; ds up leaves a running app as it is, ds restart replays run from the start; \"still starting\" (exit 0) is not a failure, read ds logs; when the app fails because a step is missing from run, propose to add it to devslot.toml rather than doing it by hand each time; ds logs reads the output of the app (-f follows, -n sets the lines); ds restart applies a change of devslot.toml, .env or [env]; leave the environment running when you hand the work back for review; ds reset deletes the data, starts the services again, and starts the app again when it was running (give Bash the same 240000 ms timeout as ds up); ds reset <service> leaves the app running: ds restart replays its preparation; ds describe \"<one line, 200 characters at most>\" [--ticket <https link of the ticket>] notes what this worktree is for (ds ui shows it): run it when you start the work, again when its subject changes, and when the Stop hook asks; ds down stops the app and the services, including processes started earlier; devslot never changes the project, with one exception: after the user's agreement, ds init creates a new devslot.toml; a new devslot.toml sets the project up only once it is on the base: report it when it does not get there by itself (the work that holds it is abandoned or never delivered, so the project stays to set up; [land] push = false, so it arrives by the pull request of the branch); when ds doctor says a service could run on a shared server, propose it once in the session, with the scale line it gives and what it changes (an empty database on the common server, the old volume kept until ds reset or a removal, one mailpit inbox for all instances), and when the user refuses for good propose [shared] enabled = false, only if no service of the project is already shared (the key turns off all sharing); otherwise, when the app hardcodes a port or a URL or needs several processes, the project declares it in devslot.toml (run, [ports] extra, [env], [web] port), ds doctor says what to change, and you never run on the default ports instead; a service's own CLI runs with ds run -- docker compose -f <dev compose> exec <service> <cli>; never pass --instance to ds: it targets another instance by name, for the user and remote clients, and an agent only acts on its own instance; never use ds ui or its address, and never open it in a browser: it is the user's interface; never run ds rm, ds prune, ds worktree rm, ds shared or delete containers or volumes by hand; when ds info --json gives a port with a shared key, that service of this instance lives on a shared server of the machine (one per image): the port is already in the environment and the .env block; a Postgres has one database and one role per instance, with the credentials there too and ds psql to open it, a mailpit is one inbox where the mails of other instances show too; you never stop, remove or empty a shared server because it holds the databases or the mails of other instances. When the devslot worktree guard is on, enter a worktree with the EnterWorktree tool before writing code or starting an environment, and run ds worktree land only after the user's explicit go-ahead (the \"ok, livre\" of the delivery, or /devslot:finish): it fast-forwards the base, then pushes it (never forced, and you never push the base yourself) and deletes the branch of the worktree on the remote when that is safe; fast-forward only: when the base moved, git rebase it in the worktree, resolve, commit, run ds worktree land again; the base does not have to be checked out in the main checkout: checked out in another worktree, it moves there with its files, and is refused while that worktree has changes; one landing at a time per base: when another one is in progress, run ds worktree land again; once the user gave that go-ahead, close the task without asking anything about the worktree or the conversation: run ds worktree land with an explicit Bash timeout of 180000 ms, read the line that starts with land: and the exit code (no line, or an unreadable one: keep the worktree); only when the exit code is 0 and the line says base=pushed or base=no-remote, leave with ExitWorktree, action remove and discard_changes true (removing it also stops the app and deletes the instance's containers and volumes, so no ds down first); base=disabled ([land] push = false): keep the worktree, push the branch (git push origin <branch>, never the base) and report that the branch is pushed and a pull request is to open; exit 3: keep the worktree and report the reason in the line (for ambiguous-remote, give git config remote.pushDefault <name>), never force; end with a report readable alone: what moved on the base, how many commits of the base outside the branch were pushed too when the land output says so, then either that the worktree and branches are deleted and the user can close the conversation, or what remains and why; the user can also type /devslot:finish, which is the go-ahead. To remove this session's worktree when the user asks, leave it with the ExitWorktree tool, action remove and discard_changes true, never keep followed by a removal command; if it says the worktree was kept, ds ls says why. When the work must start from another branch than the main checkout's, ds worktree add <name> [--from <branch>] [--base <branch>] creates the worktree from a local or already fetched branch (give Bash an explicit timeout of 180000 ms): then enter it with EnterWorktree and the same name, or start the other session with claude --worktree <name>; the base ds worktree land advances is --base, else the local branch of --from, else the branch of the main checkout.";
const MAIN_CHECKOUT_LINE: &str = "devslot worktree guard is on: this is the main checkout, read and search here; before editing files or starting an environment (ds up, ds run, ds reset) enter a worktree with the EnterWorktree tool, with a short name taken from the task; when the user approves the committed work, run ds worktree land.";
const LINKED_WORKTREE_LINE: &str = "devslot worktree guard is on: this is a linked worktree, work here; when the user approves the committed work, run ds worktree land.";
const DISABLED_LINE: &str = "devslot worktree guard is off for this checkout: devslot.local.toml sets [worktrees] require = false.";

/// How the running `ds` was installed, which decides the advice of the drift
/// line: a release is fixed by the release's own script, a clone by the
/// clone's installer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuildKind {
    Release,
    Clone,
}

impl BuildKind {
    fn from_build_value(value: &str) -> Self {
        if value == "release" {
            return Self::Release;
        }
        Self::Clone
    }

    fn advice(self) -> &'static str {
        match self {
            Self::Clone => {
                "tell the user to run scripts/install.sh in the devslot clone on main, then restart the Claude Code sessions."
            }
            Self::Release => {
                "tell the user to run /usr/share/devslot/setup-plugin.sh (or setup-plugin.sh from the release archive), which points the plugin at the release of this ds, then restart the Claude Code sessions."
            }
        }
    }
}

#[derive(Debug, Deserialize)]
struct SessionStartInput {
    cwd: PathBuf,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    session_title: Option<String>,
}

/// Reads the hook input from stdin and prints what the agent should know.
pub fn run_session_start() -> Result<u8, HookFailure> {
    let input: SessionStartInput = read_input(std::io::stdin())?;
    let machine = Machine::from_process().map_err(|error| error.to_string());
    let global = load_global_config(&machine);
    let checkout = Checkout::locate(&input.cwd).ok();
    let registry = machine
        .as_ref()
        .ok()
        .and_then(|machine| machine.store.read().ok());
    let setup = match (&checkout, &registry, &global) {
        (Some(checkout), Some(registry), Ok(global)) => setup_line_of(checkout, registry, global),
        _ => None,
    };
    let notices = notice_lines(
        guard_line_of(&input.cwd, &machine, &global),
        tunneler_line_of(&global),
        drift_line_of(
            BuildKind::from_build_value(BUILD_KIND),
            BUILD_COMMIT,
            std::env::var_os(PLUGIN_ROOT_VARIABLE)
                .as_deref()
                .map(Path::new),
        ),
        setup,
    );
    if let Ok(machine) = &machine {
        record_session(machine.paths.state_directory(), &input);
        if let Some(checkout) = &checkout {
            kept_worktrees::forget_worktree(machine.paths.state_directory(), &checkout.root);
        }
    }
    let tunneler_host = tunneler_host_of(&global);
    let info = checkout
        .as_ref()
        .zip(registry.as_ref())
        .and_then(|(checkout, registry)| {
            registered_info_of(checkout, registry, tunneler_host.as_ref())
        });
    if let Some(text) = session_text(notices.as_deref(), info.as_ref()) {
        write_stdout(&text)?;
    }
    Ok(exit_code::SUCCESS)
}

/// Records the session for `ds ls`. Silent on failure: a session that cannot
/// be named is still a session.
fn record_session(state_directory: &Path, input: &SessionStartInput) {
    let Some(session) = current_session(claude_pid_from_environment()) else {
        return;
    };
    let record = SessionRecord {
        session,
        id: input.session_id.clone(),
        title: input.session_title.clone(),
        cwd: input.cwd.clone(),
    };
    let _ = session_records::write(state_directory, &record, &is_session_alive);
}

fn load_global_config(machine: &Result<Machine, String>) -> Result<GlobalConfig, String> {
    let machine = machine.as_ref().map_err(Clone::clone)?;
    GlobalConfig::load(&machine.paths.config_file).map_err(|error| error.to_string())
}

fn notice_lines(
    guard: Option<String>,
    tunneler: Option<String>,
    drift: Option<String>,
    setup: Option<&str>,
) -> Option<String> {
    let lines: Vec<String> = [guard, tunneler, drift, setup.map(str::to_owned)]
        .into_iter()
        .flatten()
        .collect();
    if lines.is_empty() {
        return None;
    }
    Some(lines.join("\n"))
}

/// The line telling that `ds` and the plugin copy Claude Code runs come from
/// different commits; `None` when they match or when either is unknown. The
/// plugin has no version, so Claude Code names its copy after the first 12
/// characters of the commit, and the last component of the plugin root is
/// that name. Only the environment is read: no file, no git call.
fn drift_line_of(
    kind: BuildKind,
    build_commit: &str,
    plugin_root: Option<&Path>,
) -> Option<String> {
    let plugin_commit = plugin_root?.file_name()?.to_str()?;
    if !is_short_commit(plugin_commit) || !is_full_commit(build_commit) {
        return None;
    }
    if build_commit.starts_with(plugin_commit) {
        return None;
    }
    let build_short = &build_commit[..SHORT_COMMIT_LENGTH];
    let advice = kind.advice();
    Some(format!(
        "devslot is out of step: ds was built from commit {build_short} and Claude Code runs the plugin copy of commit {plugin_commit}; {advice}"
    ))
}

fn is_short_commit(text: &str) -> bool {
    text.len() == SHORT_COMMIT_LENGTH && is_lowercase_hex(text)
}

fn is_full_commit(text: &str) -> bool {
    text.len() == FULL_COMMIT_LENGTH && is_lowercase_hex(text)
}

fn is_lowercase_hex(text: &str) -> bool {
    text.chars()
        .all(|character| matches!(character, '0'..='9' | 'a'..='f'))
}

fn tunneler_line_of(global: &Result<GlobalConfig, String>) -> Option<String> {
    match &global.as_ref().ok()?.tunneler {
        TunnelerSetting::Invalid { reason } => Some(format!(
            "the [tunneler] host in the devslot config is invalid ({reason}); tell the user"
        )),
        TunnelerSetting::NotSet | TunnelerSetting::Host(_) => None,
    }
}

fn tunneler_host_of(global: &Result<GlobalConfig, String>) -> Option<TunnelerHost> {
    match &global.as_ref().ok()?.tunneler {
        TunnelerSetting::Host(host) => Some(host.clone()),
        TunnelerSetting::NotSet | TunnelerSetting::Invalid { .. } => None,
    }
}

/// The line about the worktree guard for the checkout of `directory`; `None`
/// when the guard is not on for it. A failure to find out is a line too.
fn guard_line_of(
    directory: &Path,
    machine: &Result<Machine, String>,
    global: &Result<GlobalConfig, String>,
) -> Option<String> {
    let outcome = match (machine, global) {
        (Ok(machine), Ok(global)) => guard_line_within(directory, machine, global),
        (Err(message), _) | (_, Err(message)) => Err(message.clone()),
    };
    match outcome {
        Ok(line) => line,
        Err(message) => Some(format!(
            "the devslot worktree guard could not be checked ({message}); tell the user"
        )),
    }
}

fn guard_line_within(
    directory: &Path,
    machine: &Machine,
    global: &GlobalConfig,
) -> Result<Option<String>, String> {
    if global.require.is_empty() {
        return Ok(None);
    }
    let checkout = Checkout::locate_within(directory, Deadline::starting_now(GUARD_BUDGET))
        .map_err(|error| error.to_string())?;
    let status = guard_status(
        &global.require,
        home_from_environment().as_deref(),
        &checkout,
    )
    .map_err(|error| error.to_string())?;
    Ok(match status {
        GuardStatus::Active => Some(main_checkout_line(kept_worktree_count(
            &checkout,
            machine.paths.state_directory(),
        ))),
        GuardStatus::LinkedWorktree => Some(LINKED_WORKTREE_LINE.to_owned()),
        GuardStatus::DisabledLocally => Some(DISABLED_LINE.to_owned()),
        GuardStatus::NotConfigured | GuardStatus::NotCovered => None,
    })
}

fn main_checkout_line(kept_count: Option<usize>) -> String {
    match kept_count {
        Some(count) => {
            format!(
                "{MAIN_CHECKOUT_LINE} Kept worktrees of this repository: {count} (ds ls lists them)."
            )
        }
        None => MAIN_CHECKOUT_LINE.to_owned(),
    }
}

/// How many worktrees of this repository `ds ls` lists as kept; `None` when
/// git cannot list the worktrees.
fn kept_worktree_count(checkout: &Checkout, state_directory: &Path) -> Option<usize> {
    let listed = list_worktrees(&checkout.root).ok()?;
    let count = kept_worktrees::list(state_directory)
        .iter()
        .filter(|kept| listed.iter().any(|entry| entry.is_at(&kept.path)))
        .count();
    Some(count)
}

fn registered_info_of(
    checkout: &Checkout,
    registry: &Registry,
    tunneler_host: Option<&TunnelerHost>,
) -> Option<RegisteredInfo> {
    let instance = registry.find(&checkout.root)?;
    let config = ProjectConfig::load(&checkout.root).ok()?;
    describe_registered(
        checkout,
        instance,
        &config,
        tunneler_host,
        registry,
        ServicesState::Unknown,
    )
    .ok()
}

fn session_text(notices: Option<&str>, info: Option<&RegisteredInfo>) -> Option<String> {
    let mut text = String::new();
    if let Some(notices) = notices {
        text.push_str(notices);
        text.push('\n');
    }
    if let Some(info) = info {
        text.push_str(&render_registered_info_unchecked(info));
        text.push('\n');
        text.push_str(GUIDANCE);
        text.push('\n');
    }
    if text.is_empty() { None } else { Some(text) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_say_how_to_check_the_services_and_end_with_the_guidance() {
        let info = RegisteredInfo {
            version: 1,
            registered: true,
            name: "app-3f2a".to_owned(),
            project: None,
            host: "app-3f2a.localhost".to_owned(),
            app_url: None,
            path: "/work/app".to_owned(),
            worktree: None,
            slot: 1,
            range: [20050, 20099],
            compose_file: None,
            compose_file_origin: None,
            ports: Vec::new(),
            services: ServicesState::Unknown,
            description: None,
            ticket: None,
            tunneler: None,
        };

        let text = session_text(None, Some(&info)).unwrap();

        assert!(text.contains("Services:      run ds info to check\n"));
        assert!(text.ends_with(&format!("{GUIDANCE}\n")));
    }

    #[test]
    fn should_print_the_guard_line_first_and_alone_when_the_checkout_is_not_registered() {
        let text = session_text(Some("guard line"), None);

        assert_eq!(text.as_deref(), Some("guard line\n"));
    }

    #[test]
    fn should_print_nothing_when_there_is_no_guard_line_and_no_instance() {
        assert_eq!(session_text(None, None), None);
    }

    #[test]
    fn should_put_the_tunneler_line_after_the_guard_line() {
        let notices = notice_lines(
            Some("guard".to_owned()),
            Some("tunneler".to_owned()),
            None,
            None,
        );

        assert_eq!(notices.as_deref(), Some("guard\ntunneler"));
    }

    #[test]
    fn should_give_no_notice_when_there_is_neither_guard_nor_tunneler_line() {
        assert_eq!(notice_lines(None, None, None, None), None);
    }

    #[test]
    fn should_add_the_kept_worktree_count_to_the_main_checkout_line() {
        let line = main_checkout_line(Some(3));

        assert!(line.contains("EnterWorktree"));
        assert!(line.contains("ds worktree land"));
        assert!(line.ends_with("Kept worktrees of this repository: 3 (ds ls lists them)."));
        assert_eq!(main_checkout_line(None), MAIN_CHECKOUT_LINE);
    }

    const BUILD: &str = "36294cdd320a1111111111111111111111111111";

    fn drift_for(build: &str, root: &str) -> Option<String> {
        drift_line_of(BuildKind::Clone, build, Some(Path::new(root)))
    }

    #[test]
    fn should_put_the_drift_line_after_the_tunneler_line() {
        let notices = notice_lines(
            None,
            Some("tunneler".to_owned()),
            Some("drift".to_owned()),
            None,
        );

        assert_eq!(notices.as_deref(), Some("tunneler\ndrift"));
    }

    #[test]
    fn should_say_both_short_commits_when_the_plugin_copy_is_another_commit() {
        let line = drift_for(
            BUILD,
            "/home/u/.claude/plugins/cache/devslot/devslot/cc52b387482e",
        );

        assert_eq!(
            line.as_deref(),
            Some(
                "devslot is out of step: ds was built from commit 36294cdd320a and Claude Code runs the plugin copy of commit cc52b387482e; tell the user to run scripts/install.sh in the devslot clone on main, then restart the Claude Code sessions."
            )
        );
    }

    #[test]
    fn should_advise_the_release_script_when_ds_is_a_release_build() {
        let line = drift_line_of(
            BuildKind::Release,
            BUILD,
            Some(Path::new("/cache/devslot/devslot/cc52b387482e")),
        );

        assert_eq!(
            line.as_deref(),
            Some(
                "devslot is out of step: ds was built from commit 36294cdd320a and Claude Code runs the plugin copy of commit cc52b387482e; tell the user to run /usr/share/devslot/setup-plugin.sh (or setup-plugin.sh from the release archive), which points the plugin at the release of this ds, then restart the Claude Code sessions."
            )
        );
    }

    #[test]
    fn should_read_the_build_kind_and_default_to_clone() {
        assert_eq!(BuildKind::from_build_value("release"), BuildKind::Release);
        assert_eq!(BuildKind::from_build_value("clone"), BuildKind::Clone);
        assert_eq!(BuildKind::from_build_value(""), BuildKind::Clone);
    }

    #[test]
    fn should_give_no_drift_line_when_the_build_commit_starts_with_the_plugin_copy_name() {
        assert_eq!(
            drift_for(BUILD, "/cache/devslot/devslot/36294cdd320a"),
            None
        );
    }

    #[test]
    fn should_give_no_drift_line_when_the_build_commit_is_unknown() {
        assert_eq!(drift_for("", "/cache/devslot/devslot/cc52b387482e"), None);
        assert_eq!(
            drift_for("not-a-commit", "/cache/devslot/devslot/cc52b387482e"),
            None
        );
    }

    #[test]
    fn should_give_no_drift_line_when_the_plugin_root_is_unknown() {
        assert_eq!(drift_line_of(BuildKind::Clone, BUILD, None), None);
        assert_eq!(drift_for(BUILD, ""), None);
    }

    #[test]
    fn should_give_no_drift_line_when_the_plugin_root_is_not_named_after_a_short_commit() {
        for root in [
            "/cache/devslot/devslot/0.2.0",
            "/cache/devslot/devslot/CC52B387482E",
            "/cache/devslot/devslot/cc52b387482",
            "/cache/devslot/devslot/cc52b387482ef",
            "/cache/devslot/devslot/cc52b387482z",
        ] {
            assert_eq!(drift_for(BUILD, root), None, "{root}");
        }
    }
}
