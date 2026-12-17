//! A guard rail against agent commands that delete devslot data or start an
//! environment from a checkout that must not run one. It reads the text of a
//! shell command, so it is not a sandbox: a command built at run time gets
//! through, and a quoted string such as `echo "ds rm"` is denied too.

use std::path::Path;

use crate::paths::{DevslotPaths, PathVariables};

const SEPARATORS: [char; 9] = [';', '&', '|', '(', ')', '{', '}', '\n', '`'];
const LINE_CONTINUATION: &str = "\\\n";
const QUOTES: [char; 2] = ['"', '\''];
const WRAPPERS: [&str; 22] = [
    "sudo", "env", "command", "exec", "nohup", "time", "then", "do", "else", "!", "timeout",
    "nice", "ionice", "stdbuf", "xargs", "watch", "if", "elif", "while", "until", "eval",
    "builtin",
];
const DESTRUCTIVE_SUBCOMMANDS: [&str; 3] = ["rm", "prune", "shared"];
const UI_SUBCOMMAND: &str = "ui";
const UI_SERVER_ACTIONS: [&str; 2] = ["start", "stop"];
const STATE_HOME_ASSIGNMENT: &str = "XDG_STATE_HOME=";
const CONFIG_HOME_ASSIGNMENT: &str = "XDG_CONFIG_HOME=";
const LOOPBACK_HOSTS: [&str; 4] = ["localhost", "127.0.0.1", "[::1]", "0.0.0.0"];
const PARENT_COMPONENT: &str = "..";
const ENVIRONMENT_SUBCOMMANDS: [&str; 4] = ["up", "run", "reset", "restart"];
const SHELLS: [&str; 4] = ["sh", "bash", "zsh", "dash"];
const SYSTEMCTL_PROGRAM: &str = "systemctl";
const UI_UNIT_NAMES: [&str; 2] = ["devslot-ui", "devslot-ui.service"];
const ENVIRONMENT_CANCELLING_OPTIONS: [&str; 4] = ["-u", "-i", "-", "--ignore-environment"];
const UNSET_OPTION_PREFIX: &str = "--unset";
const PROGRAM_NAME: &str = "ds";
const PROGRAM_PATH_SUFFIX: &str = "/ds";
const RUN_SUBCOMMAND: &str = "run";
const HOOK_SUBCOMMAND: &str = "hook";
const INTERNAL_SUBCOMMAND: &str = "internal";
const WORKTREE_SUBCOMMAND: &str = "worktree";
const WORKTREE_REMOVE_ACTION: &str = "rm";
const COMMAND_SEPARATOR: &str = "--";
const INSTANCE_OPTION: &str = "--instance";
const INSTANCE_OPTION_PREFIX: &str = "--instance=";
const COLOR_OPTION: &str = "--color";
const COLOR_OPTION_PREFIX: &str = "--color=";

/// Whether `command` runs `ds rm`, `ds prune`, `ds worktree rm`, `ds ui start`,
/// `ds ui stop` (unless that very command is given a config folder and a state
/// folder of its own, see `has_isolated_locations`), any
/// `ds hook` command, or any `ds` command with `--instance` (Claude Code runs the hooks itself, never through the
/// Bash tool, so only an agent calling one by hand is blocked): `ds` as a whole word, at the
/// start of the command or after a separator, a wrapper such as `sudo`,
/// `env`, `timeout` or `xargs`, a variable assignment, a shell keyword, or a
/// path ending in `/ds`, followed by `rm` or `prune`. Quotes and a leading
/// backslash on a word are ignored, and the command after `ds run --` is
/// checked too. A quoted text is also read as a command of its own, so
/// `bash -c 'ds rm'` is denied.
pub fn is_destructive_ds_command(command: &str) -> bool {
    command
        .replace(LINE_CONTINUATION, " ")
        .split(is_separator)
        .any(is_destructive_segment)
}

/// Whether one segment, or a quoted text inside it read as a command of its
/// own, is a destructive `ds` command. A quoted text inherits the assignments
/// written before the program of its segment when that program is a shell
/// (which runs the text) or `ds` itself (the quotes only protect an argument).
fn is_destructive_segment(segment: &str) -> bool {
    let words = words_of(segment);
    if is_destructive_words(&words, &[]) {
        return true;
    }
    if is_systemctl_on_ui_unit(&words) {
        return true;
    }
    let program_start = program_index(&words).unwrap_or(words.len());
    let inherited = if words
        .get(program_start)
        .is_some_and(|word| is_shell(word) || is_ds_program(word))
    {
        &words[..program_start]
    } else {
        &[]
    };
    segment
        .split(|character| QUOTES.contains(&character))
        .any(|quoted| is_destructive_words(&words_of(quoted), inherited))
}

/// Whether `text` names a loopback host (`localhost`, `127.0.0.1`, `[::1]`,
/// `0.0.0.0`) and the number `port` as a whole number: `localhost:19999` as well
/// as `HTTPConnection("localhost", 19999)` or `nc localhost 19999`.
pub fn mentions_ui_address(text: &str, port: u16) -> bool {
    let lowered = text.to_lowercase();
    mentions_loopback_host(&lowered) && contains_whole_number(&lowered, &port.to_string())
}

fn contains_whole_number(text: &str, number: &str) -> bool {
    text.match_indices(number).any(|(index, _)| {
        let before = text[..index].chars().next_back();
        let after = text[index + number.len()..].chars().next();
        !before.is_some_and(|character| character.is_ascii_digit())
            && !after.is_some_and(|character| character.is_ascii_digit())
    })
}

/// Whether `text` names a loopback host at all: a cheap test before the
/// configuration that holds the port is read.
pub fn mentions_loopback_host(text: &str) -> bool {
    let lowered = text.to_lowercase();
    LOOPBACK_HOSTS.iter().any(|host| lowered.contains(host))
}

/// Whether `command` runs `ds up`, `ds restart`, `ds run` or `ds reset`, found the way
/// [`is_destructive_ds_command`] finds its commands.
pub fn is_environment_ds_command(command: &str) -> bool {
    ds_subcommands(command)
        .iter()
        .any(|subcommand| ENVIRONMENT_SUBCOMMANDS.contains(&subcommand.as_str()))
}

/// The distinct `ds` subcommands that `command` runs, in order of first
/// appearance, found the way [`is_destructive_ds_command`] finds its
/// commands: `ds up && ds info` gives `up` and `info`, and `ds run -- ds
/// reset` gives `run` and `reset`.
pub fn ds_subcommands(command: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for subcommand in command_segments(command)
        .iter()
        .flat_map(|segment| subcommands_of_segment(segment))
    {
        if !found.contains(&subcommand) {
            found.push(subcommand);
        }
    }
    found
}

fn command_segments(command: &str) -> Vec<String> {
    let command = command.replace(LINE_CONTINUATION, " ");
    let by_separator = command.split(is_separator).map(str::to_owned);
    let by_quote = command
        .split(|character| is_separator(character) || QUOTES.contains(&character))
        .map(str::to_owned);
    by_separator.chain(by_quote).collect()
}

fn is_separator(character: char) -> bool {
    SEPARATORS.contains(&character)
}

fn words_of(segment: &str) -> Vec<String> {
    segment.split_whitespace().map(plain_word).collect()
}

fn subcommands_of_segment(segment: &str) -> Vec<String> {
    subcommands_of_words(&words_of(segment))
}

fn subcommands_of_words(words: &[String]) -> Vec<String> {
    let Some(start) = ds_program_index(words) else {
        return Vec::new();
    };
    if !is_ds_program(&words[start]) {
        return Vec::new();
    }
    let mut rest = words[start + 1..].iter().map(String::as_str);
    let Some(subcommand) = subcommand_of(&mut rest) else {
        return Vec::new();
    };
    let mut found = vec![subcommand.to_owned()];
    if subcommand == RUN_SUBCOMMAND {
        found.extend(subcommands_of_words(&nested_command(rest)));
    }
    found
}

fn nested_command<'a>(rest: impl Iterator<Item = &'a str>) -> Vec<String> {
    rest.skip_while(|word| *word != COMMAND_SEPARATOR)
        .skip(1)
        .map(str::to_owned)
        .collect()
}

fn plain_word(word: &str) -> String {
    let unquoted: String = word
        .chars()
        .filter(|character| !QUOTES.contains(character))
        .collect();
    unquoted.trim_start_matches('\\').to_owned()
}

fn is_destructive_words(words: &[String], inherited_assignments: &[String]) -> bool {
    let Some(start) = ds_program_index(words) else {
        return false;
    };
    if !is_ds_program(&words[start]) {
        return false;
    }
    if has_instance_option(&words[start + 1..]) {
        return true;
    }
    let assignments: Vec<String> = inherited_assignments
        .iter()
        .chain(&words[..start])
        .cloned()
        .collect();
    let mut rest = words[start + 1..].iter().map(String::as_str);
    match subcommand_of(&mut rest) {
        Some(subcommand) if DESTRUCTIVE_SUBCOMMANDS.contains(&subcommand) => true,
        Some(HOOK_SUBCOMMAND | INTERNAL_SUBCOMMAND) => true,
        Some(WORKTREE_SUBCOMMAND) => subcommand_of(&mut rest) == Some(WORKTREE_REMOVE_ACTION),
        Some(UI_SUBCOMMAND) => {
            !has_isolated_locations(&assignments) && is_ui_server_action(&mut rest)
        }
        Some(RUN_SUBCOMMAND) => is_destructive_words(&nested_command(rest), &assignments),
        _ => false,
    }
}

fn is_shell(word: &str) -> bool {
    SHELLS.contains(&word.rsplit('/').next().unwrap_or(word))
}

/// Whether the words run `systemctl` on the unit of the real server, which
/// would stop the user's interface the way `ds ui stop` does.
fn is_systemctl_on_ui_unit(words: &[String]) -> bool {
    words
        .iter()
        .position(|word| word.rsplit('/').next() == Some(SYSTEMCTL_PROGRAM))
        .is_some_and(|start| {
            words[start + 1..]
                .iter()
                .any(|word| UI_UNIT_NAMES.contains(&word.as_str()))
        })
}

fn is_ui_server_action<'a>(words: &mut impl Iterator<Item = &'a str>) -> bool {
    subcommand_of(words).is_some_and(|action| UI_SERVER_ACTIONS.contains(&action))
}

/// Whether the assignments written before one `ds` command (`NAME=value`
/// words ahead of the program, `env` arguments included) send devslot to a
/// config folder and a state folder of its own: both `XDG_CONFIG_HOME` and
/// `XDG_STATE_HOME` assigned, every time, to an absolute path with no `..`
/// that differs from the default one. An `export` or a bare assignment on a
/// line of its own does not count: the next command is judged alone. A server
/// started that way has its own unit, so it never is the user's interface.
fn has_isolated_locations(assignments: &[String]) -> bool {
    if assignments.iter().any(|word| cancels_environment(word)) {
        return false;
    }
    let words = assignments;
    let states = assigned_values(words, STATE_HOME_ASSIGNMENT);
    let configs = assigned_values(words, CONFIG_HOME_ASSIGNMENT);
    !states.is_empty()
        && !configs.is_empty()
        && states
            .iter()
            .all(|state| configs.iter().all(|config| is_isolated_pair(state, config)))
}

/// Whether an option of `env` or of a wrapper removes a variable of the
/// environment the command is given.
fn cancels_environment(word: &str) -> bool {
    ENVIRONMENT_CANCELLING_OPTIONS.contains(&word) || word.starts_with(UNSET_OPTION_PREFIX)
}

fn assigned_values<'a>(words: &'a [String], assignment: &str) -> Vec<&'a str> {
    words
        .iter()
        .filter_map(|word| word.strip_prefix(assignment))
        .collect()
}

fn is_isolated_pair(state_home: &str, config_home: &str) -> bool {
    if !is_plain_absolute_path(state_home) || !is_plain_absolute_path(config_home) {
        return false;
    }
    let home = std::env::var_os("HOME");
    let defaults = DevslotPaths::from_variables(&PathVariables {
        config_home: None,
        state_home: None,
        home: home.clone(),
    });
    let assigned = DevslotPaths::from_variables(&PathVariables {
        config_home: Some(config_home.into()),
        state_home: Some(state_home.into()),
        home,
    });
    match (defaults, assigned) {
        (Ok(defaults), Ok(assigned)) => {
            assigned.state_directory() != defaults.state_directory()
                && assigned.config_file != defaults.config_file
        }
        _ => false,
    }
}

fn is_plain_absolute_path(value: &str) -> bool {
    let path = Path::new(value);
    path.is_absolute()
        && path
            .components()
            .all(|component| component.as_os_str() != PARENT_COMPONENT)
}

/// Whether the arguments of a `ds` command, up to a `--`, name `--instance`:
/// it is for people and remote clients, an agent only acts on its own instance.
fn has_instance_option(arguments: &[String]) -> bool {
    arguments
        .iter()
        .take_while(|word| word.as_str() != COMMAND_SEPARATOR)
        .any(|word| is_instance_option(word))
}

/// Whether `word` reads as `--instance` once the shell removes its escapes
/// (`--inst\ance`, `$'--instance'`): a looser match, because denying more is cheap.
fn is_instance_option(word: &str) -> bool {
    let unescaped: String = word
        .chars()
        .filter(|character| *character != '\\')
        .collect();
    let plain = unescaped.trim_start_matches('$');
    plain == INSTANCE_OPTION || plain.starts_with(INSTANCE_OPTION_PREFIX)
}

/// The index of the `ds` program: the program found by [`program_index`], or,
/// after a wrapper whose option takes a value (`env -u NAME`, `timeout -s
/// KILL 5`, `sudo -u user`), the first word that names `ds`.
fn ds_program_index(words: &[String]) -> Option<usize> {
    let start = program_index(words)?;
    let has_wrapper = words[..start]
        .iter()
        .any(|word| WRAPPERS.contains(&word.as_str()));
    if is_ds_program(&words[start]) || !has_wrapper {
        return Some(start);
    }
    words[start..]
        .iter()
        .position(|word| is_ds_program(word))
        .map_or(Some(start), |offset| Some(start + offset))
}

fn program_index(words: &[String]) -> Option<usize> {
    let mut has_wrapper = false;
    for (index, word) in words.iter().enumerate() {
        let is_wrapper = WRAPPERS.contains(&word.as_str());
        let is_option_value = has_wrapper && word.starts_with(|first: char| first.is_ascii_digit());
        if !(is_wrapper || is_option_value || word.starts_with('-') || is_assignment(word)) {
            return Some(index);
        }
        has_wrapper |= is_wrapper;
    }
    None
}

fn is_ds_program(word: &str) -> bool {
    word == PROGRAM_NAME || word.ends_with(PROGRAM_PATH_SUFFIX)
}

fn is_assignment(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    name.chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn subcommand_of<'a>(words: &mut impl Iterator<Item = &'a str>) -> Option<&'a str> {
    while let Some(word) = words.next() {
        if word == COLOR_OPTION {
            words.next();
            continue;
        }
        if word.starts_with(COLOR_OPTION_PREFIX) {
            continue;
        }
        return Some(word);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_deny_ds_rm_and_ds_prune_when_they_stand_alone() {
        for command in ["ds rm", "ds rm --yes", "ds prune", "ds prune --yes"] {
            assert!(is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_deny_a_ds_command_with_the_instance_option() {
        for command in [
            "ds up --instance app-3f2a",
            "ds down --instance=app-3f2a",
            "ds --color never restart --instance app-3f2a",
            "cd /tmp && ds logs -f --instance app-3f2a",
            "timeout 5 ds up --no-wait --instance x",
            "ds run -- ds up --instance x",
            "bash -c 'ds up --instance x'",
            "ds down --inst\\ance x",
            "ds down $'--instance' x",
        ] {
            assert!(is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_allow_the_instance_option_of_another_program() {
        for command in [
            "ds up",
            "ds run -- other --instance x",
            "ls --instance x",
            "ds logs -n 20",
        ] {
            assert!(!is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_deny_the_internal_commands_systemd_runs() {
        for command in [
            "ds internal launch-app app-3f2a",
            "timeout 5 ds internal launch-app app-3f2a",
            "cd x && ds internal launch-app app-3f2a",
            "ds run -- ds internal launch-app app-3f2a",
        ] {
            assert!(is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_deny_ds_shared_and_allow_ds_psql() {
        assert!(is_destructive_ds_command("ds shared reset postgres-16"));
        assert!(is_destructive_ds_command(
            "cd x && ds shared restart postgres-16"
        ));
        assert!(!is_destructive_ds_command("ds psql"));
        assert!(!is_destructive_ds_command("ds psql database"));
    }

    #[test]
    fn should_deny_the_command_when_it_follows_a_separator() {
        for command in [
            "cd x && ds prune --yes",
            "cd x; ds rm",
            "false || ds rm",
            "echo a | ds rm",
            "(ds rm)",
            "echo a\nds prune",
            "sleep 1 & ds rm",
            "if true; then ds rm; fi",
        ] {
            assert!(is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_deny_the_command_when_it_goes_through_a_wrapper_or_a_path() {
        for command in [
            "/usr/local/bin/ds rm",
            "~/.cargo/bin/ds prune --yes",
            "sudo ds rm",
            "env FOO=1 ds rm",
            "FOO=1 ds prune",
            "ds --color never rm",
            "ds --color=never prune",
            "bash -c 'ds rm --yes'",
            "bash -c \"ds prune\"",
            "ds 'rm'",
            "\"ds\" rm",
            "\\ds rm",
            "d\"s\" rm",
            "ds run -- ds rm --yes",
            "ds run -- bash -c 'ds prune'",
            "ds worktree rm feat",
            "ds worktree rm ./x --yes --force",
            "ds worktree 'rm' feat",
            "ds --color never worktree rm feat",
            "ds worktree --color=never rm feat",
            "/usr/local/bin/ds worktree rm feat",
            "sudo ds worktree rm feat",
            "cd x && ds worktree rm feat",
            "bash -c 'ds worktree rm feat'",
            "ds run -- ds worktree rm feat",
            "ds worktree \\\n  rm feat",
            "ds hook worktree-remove",
            "ds hook worktree-create",
            "ds hook pre-tool-use",
            "ds hook session-start",
            "ds hook",
            "echo '{}' | ds hook worktree-remove",
            "timeout 5 ds hook worktree-remove",
            "ds run -- ds hook worktree-remove",
            "timeout 5 ds rm",
            "timeout --foreground 10s ds prune",
            "nice -n 10 ds prune",
            "ionice -c 2 ds rm",
            "stdbuf -oL ds rm",
            "xargs ds rm",
            "ds \\\n  prune --yes",
            "if ds rm --yes; then echo done; fi",
            "until ds prune --yes; do sleep 1; done",
            "while ds rm; do :; done",
            "eval ds rm --yes",
            "builtin exec ds rm",
            "watch -n 1 ds rm",
        ] {
            assert!(is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_deny_a_quoted_ds_rm_as_a_known_false_positive() {
        assert!(is_destructive_ds_command("echo \"ds rm\""));
    }

    #[test]
    fn should_allow_the_commands_agents_need() {
        for command in [
            "ds up",
            "ds reset",
            "ds reset postgres",
            "ds info --json",
            "ds run -- rm -rf build",
            "ds ensure",
            "ds",
            "ds run -- ds reset",
            "ds worktree",
            "ds worktree --help",
            "ds worktree -h",
            "ds worktree help",
            "ds run -- ds worktree --help",
            "ds run -- echo rm",
            "timeout 5 ds up",
        ] {
            assert!(!is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_allow_a_different_word_that_only_looks_like_the_command() {
        for command in [
            "dsrm",
            "ds rmx",
            "ds prunes",
            "ds hooks",
            "ds worktrees rm",
            "echo ds hook worktree-remove",
            "grep hook file",
            "xds rm",
            "ls /ds/rm",
            "echo ds rm",
            "rm -rf build",
            "grep ds rm file",
        ] {
            assert!(!is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_name_the_subcommand_of_every_ds_command() {
        assert_eq!(ds_subcommands("ds up --no-run"), ["up"]);
        assert_eq!(
            ds_subcommands("cd x && ds info --json; ds reset"),
            ["info", "reset"]
        );
        assert_eq!(ds_subcommands("ds run -- ds reset"), ["run", "reset"]);
        assert_eq!(
            ds_subcommands("sudo /usr/local/bin/ds --color never up"),
            ["up"]
        );
        assert_eq!(
            ds_subcommands("bash -c 'ds up'")
                .first()
                .map(String::as_str),
            Some("up")
        );
    }

    #[test]
    fn should_name_nothing_when_no_ds_command_runs() {
        for command in ["ls", "echo ds up", "dsup", "xds up", "grep ds file", "ds"] {
            assert_eq!(ds_subcommands(command), Vec::<String>::new(), "{command}");
        }
    }

    #[test]
    fn should_see_ds_up_ds_run_and_ds_reset_as_environment_commands() {
        for command in [
            "ds up",
            "ds up --no-run",
            "ds restart",
            "cd x && ds restart",
            "ds run -- pnpm dev",
            "ds reset postgres",
            "cd x && ds up",
            "timeout 5 ds up",
            "\\ds 'up'",
        ] {
            assert!(is_environment_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_not_see_the_other_commands_as_environment_commands() {
        for command in [
            "ds info --json",
            "ds ensure",
            "ds doctor",
            "ds ls",
            "ds down",
            "ds logs -f",
            "upload",
            "echo ds",
        ] {
            assert!(!is_environment_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_deny_starting_and_stopping_the_web_interface_server() {
        for command in [
            "ds ui start",
            "ds ui stop",
            "ds --color never ui start",
            "cd /tmp && ds ui stop",
            "timeout 5 ds ui start",
            "ds run -- ds ui start",
            "bash -c 'ds ui stop'",
            "ds ui \\\n  start",
        ] {
            assert!(is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_allow_reading_the_state_of_the_web_interface() {
        for command in ["ds ui status", "ds ui", "ds ui --help", "ds ls"] {
            assert!(!is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_allow_starting_the_server_when_config_and_state_folders_are_isolated() {
        for command in [
            "XDG_STATE_HOME=/tmp/box/state XDG_CONFIG_HOME=/tmp/box/config ds ui start",
            "ds run -- true; XDG_STATE_HOME=/tmp/box/state XDG_CONFIG_HOME=/tmp/box/config ds ui start",
            "env XDG_CONFIG_HOME='/tmp/box/config' XDG_STATE_HOME=\"/tmp/box/state\" ds ui stop",
        ] {
            assert!(!is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_judge_the_isolation_of_each_ds_command_alone() {
        for command in [
            "XDG_STATE_HOME=/tmp/box/state XDG_CONFIG_HOME=/tmp/box/config ds ui start && ds ui stop",
            "XDG_STATE_HOME=/tmp/s; XDG_CONFIG_HOME=/tmp/c; ds ui start",
            "export XDG_STATE_HOME=/tmp/s; export XDG_CONFIG_HOME=/tmp/c; ds ui start",
            "echo XDG_STATE_HOME=/tmp/s XDG_CONFIG_HOME=/tmp/c; ds ui start",
        ] {
            assert!(is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_not_hand_the_assignments_to_a_shell_that_only_reads_a_pipe() {
        for command in [
            "XDG_STATE_HOME=/tmp/s XDG_CONFIG_HOME=/tmp/c echo 'ds ui stop' | sh",
            "XDG_STATE_HOME=/tmp/s XDG_CONFIG_HOME=/tmp/c printf '%s' 'ds ui stop' | bash",
        ] {
            assert!(is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_hand_the_assignments_to_a_shell_that_runs_the_quoted_text() {
        let command = "XDG_STATE_HOME=/tmp/s XDG_CONFIG_HOME=/tmp/c bash -c 'ds ui start'";

        assert!(!is_destructive_ds_command(command));
    }

    #[test]
    fn should_find_ds_after_a_wrapper_option_that_takes_a_value() {
        for command in [
            "env -u FOO ds ui start",
            "timeout -s KILL 5 ds ui start",
            "timeout -s KILL 5 ds rm",
            "sudo -u me ds ui start",
            "XDG_STATE_HOME=/tmp/a XDG_CONFIG_HOME=/tmp/b env -u XDG_STATE_HOME ds ui stop",
            "XDG_STATE_HOME=/tmp/a XDG_CONFIG_HOME=/tmp/b ds run -- env -u XDG_STATE_HOME ds ui start",
            "XDG_STATE_HOME=/tmp/a XDG_CONFIG_HOME=/tmp/b bash -c 'env -u XDG_STATE_HOME ds ui start'",
        ] {
            assert!(is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_deny_systemctl_on_the_unit_of_the_real_server() {
        for command in [
            "systemctl --user stop devslot-ui",
            "systemctl --user restart devslot-ui.service",
            "sudo systemctl --user kill devslot-ui.service",
            "timeout -s KILL 5 systemctl --user stop devslot-ui.service",
        ] {
            assert!(is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_allow_systemctl_on_other_units() {
        for command in [
            "systemctl --user status devslot-ui-4dcbd01f.service",
            "systemctl --user stop devslot-app-x.service",
            "systemctl --user list-units",
        ] {
            assert!(!is_destructive_ds_command(command), "{command}");
        }
    }

    #[test]
    fn should_keep_the_isolation_of_a_command_that_ds_run_starts() {
        let command =
            "XDG_STATE_HOME=/tmp/box/state XDG_CONFIG_HOME=/tmp/box/config ds run -- ds ui start";

        assert!(!is_destructive_ds_command(command));
    }

    #[test]
    fn should_deny_starting_the_server_when_one_folder_stays_the_default_or_cannot_be_read() {
        let home = std::env::var("HOME").unwrap();
        for command in [
            "XDG_STATE_HOME=/tmp/box/state ds ui start".to_owned(),
            "XDG_CONFIG_HOME=/tmp/box/config ds ui start".to_owned(),
            format!(
                "XDG_STATE_HOME={home}/.local/state XDG_CONFIG_HOME=/tmp/box/config ds ui start"
            ),
            format!("XDG_STATE_HOME=/tmp/box/state XDG_CONFIG_HOME={home}/.config ds ui start"),
            "XDG_STATE_HOME=$HOME/.local/state XDG_CONFIG_HOME=/tmp/box/config ds ui start"
                .to_owned(),
            "XDG_STATE_HOME=~/.local/state XDG_CONFIG_HOME=/tmp/box/config ds ui start".to_owned(),
            "XDG_STATE_HOME=/tmp/../x XDG_CONFIG_HOME=/tmp/box/config ds ui start".to_owned(),
            "XDG_STATE_HOME=relative XDG_CONFIG_HOME=/tmp/box/config ds ui start".to_owned(),
            format!(
                "XDG_STATE_HOME=/tmp/box/state XDG_CONFIG_HOME=/tmp/box/config XDG_STATE_HOME={home}/.local/state ds ui start"
            ),
        ] {
            assert!(is_destructive_ds_command(&command), "{command}");
        }
    }

    #[test]
    fn should_find_the_address_of_the_interface_whatever_the_loopback_spelling() {
        for text in [
            "curl http://localhost:19999/api/state",
            "curl -s 127.0.0.1:19999",
            "open http://[::1]:19999/",
            "wget 0.0.0.0:19999",
            "curl http://LOCALHOST:19999",
            "{\"url\":\"http://localhost:19999\"}",
        ] {
            assert!(mentions_ui_address(text, 19999), "{text}");
        }
    }

    #[test]
    fn should_find_the_address_of_the_interface_when_host_and_port_are_apart() {
        for text in [
            "python3 -c 'http.client.HTTPConnection(\"localhost\",19999)'",
            "printf 'GET /' | nc localhost 19999",
            "socat - TCP:127.0.0.1,19999",
        ] {
            assert!(mentions_ui_address(text, 19999), "{text}");
        }
    }

    #[test]
    fn should_not_take_another_port_or_a_longer_number_for_the_interface() {
        for text in [
            "curl http://localhost:29999",
            "curl http://localhost:199990",
            "curl http://localhost:1999",
            "curl http://example.com:19999",
            "19999",
        ] {
            assert!(!mentions_ui_address(text, 19999), "{text}");
        }
    }
}
