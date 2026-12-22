//! What a repository that has no `devslot.toml` shows of its app, and the
//! file that sets it up. Only reads files: no Docker, no git, no code of the
//! repository.

use std::collections::BTreeSet;
use std::path::Path;

use serde::Serialize;

use serde::{Deserialize, Deserializer};
use toml_edit::{Array, DocumentMut, Item, Table, value};

use crate::compose::selection::{DevComposeSelection, select_dev_compose};
use crate::project::bounded_read::{BoundedRead, read_bounded};
use crate::project_config::{CONFIG_FILE, ProjectConfig, check_variable_name, has_port_suffix};

const PACKAGE_MANIFEST: &str = "package.json";
const APP_SCRIPTS: [&str; 2] = ["dev", "start"];
const COMPOSE_ONLY_CONFIG: &str =
    "# devslot configuration: ds up starts the compose services only.\n";

#[derive(Debug, Default, Deserialize)]
struct PackageManifest {
    #[serde(default, deserialize_with = "keys_of")]
    scripts: BTreeSet<String>,
}

fn keys_of<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BTreeSet<String>, D::Error> {
    let entries = serde_json::Map::deserialize(deserializer)?;
    Ok(entries.into_iter().map(|(key, _)| key).collect())
}

/// The `dev` and `start` scripts the root `package.json` has.
pub fn app_scripts(root: &Path) -> Vec<&'static str> {
    let Ok(BoundedRead::Bytes(bytes)) = read_bounded(&root.join(PACKAGE_MANIFEST)) else {
        return Vec::new();
    };
    let manifest: PackageManifest = serde_json::from_slice(&bytes).unwrap_or_default();
    APP_SCRIPTS
        .into_iter()
        .filter(|script| manifest.scripts.contains(*script))
        .collect()
}

/// Whether the checkout has a compose file devslot would use.
pub fn has_dev_compose(root: &Path) -> bool {
    matches!(
        select_dev_compose(root, None),
        DevComposeSelection::Selected(_)
    )
}

/// Whether `devslot.toml` is there, a symbolic link included, even a broken one.
pub fn has_project_config(root: &Path) -> bool {
    root.join(CONFIG_FILE).symlink_metadata().is_ok()
}

/// Whether the checkout is one to set up: no `devslot.toml`, but a sign of an
/// app, a compose file or a `dev` or `start` script.
pub fn is_setup_missing(root: &Path) -> bool {
    !has_project_config(root) && (has_dev_compose(root) || !app_scripts(root).is_empty())
}

/// Whether devslot is set up in a checkout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupState {
    /// It has a `devslot.toml` and something to launch.
    Ready,
    /// It shows an app but has no `devslot.toml`.
    ToConfigure,
}

/// The state of the checkout at `root`, from its files; `None` when it shows
/// no app.
pub fn setup_state(root: &Path) -> Option<SetupState> {
    if is_setup_missing(root) {
        return Some(SetupState::ToConfigure);
    }
    is_ready(root).then_some(SetupState::Ready)
}

fn is_ready(root: &Path) -> bool {
    if !has_project_config(root) {
        return false;
    }
    let Ok(config) = ProjectConfig::load(root) else {
        return false;
    };
    let has_declared_port = !config.extra_ports.names.is_empty() || config.web_port.is_some();
    config.run.is_some()
        || has_declared_port
        || matches!(
            select_dev_compose(root, config.compose_file.as_deref()),
            DevComposeSelection::Selected(_)
        )
}

/// The names among `variables` a web port could be taken from. Anything that
/// is not a usable variable name is dropped: the names come from the
/// repository and are shown to an agent.
pub fn port_variables<'a>(variables: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    variables
        .filter(|name| has_port_suffix(name) && check_variable_name(name).is_ok())
        .collect()
}

/// The text of a new `devslot.toml`: the app and its web port, or only a
/// comment when there is neither.
pub fn render_config(run: Option<&str>, web_port: Option<&str>) -> String {
    let mut document = DocumentMut::new();
    if let Some(command) = run {
        document["run"] = value(command);
    }
    if let Some(variable) = web_port {
        let mut ports = Table::new();
        ports["extra"] = value(Array::from_iter([variable]));
        document["ports"] = Item::Table(ports);
        let mut web = Table::new();
        web["port"] = value(variable);
        document["web"] = Item::Table(web);
    }
    let text = document.to_string();
    if text.is_empty() {
        return COMPOSE_ONLY_CONFIG.to_owned();
    }
    text
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use pretty_assertions::assert_eq;

    use super::*;

    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let directory = tempfile::tempdir().unwrap();
        for (name, content) in files {
            std::fs::write(directory.path().join(name), content).unwrap();
        }
        directory
    }

    #[test]
    fn should_list_the_dev_and_start_scripts_when_the_manifest_has_them() {
        let root = project(&[(
            "package.json",
            r#"{"scripts": {"start": "node .", "build": "tsc", "dev": "vite"}}"#,
        )]);

        assert_eq!(app_scripts(root.path()), ["dev", "start"]);
    }

    #[test]
    fn should_list_no_script_when_the_manifest_is_not_readable_json() {
        let root = project(&[("package.json", "{")]);

        assert_eq!(app_scripts(root.path()), [] as [&str; 0]);
    }

    #[test]
    fn should_tell_a_setup_is_missing_when_there_is_a_compose_file_or_an_app_script() {
        for files in [
            [("compose.yaml", "services: {}\n")],
            [("package.json", r#"{"scripts": {"dev": "vite"}}"#)],
        ] {
            assert!(is_setup_missing(project(&files).path()), "{files:?}");
        }
    }

    #[test]
    fn should_tell_no_setup_is_missing_when_the_configuration_exists_or_nothing_shows_an_app() {
        let configured = project(&[("devslot.toml", ""), ("compose.yaml", "services: {}\n")]);
        let linked = project(&[("compose.yaml", "services: {}\n")]);
        symlink("nowhere", linked.path().join("devslot.toml")).unwrap();
        let library = project(&[("package.json", r#"{"scripts": {"test": "vitest"}}"#)]);

        for root in [configured, linked, library] {
            assert!(!is_setup_missing(root.path()));
        }
    }

    #[test]
    fn should_be_ready_when_the_configuration_gives_something_to_launch() {
        for files in [
            vec![("devslot.toml", "run = \"pnpm dev\"\n")],
            vec![("devslot.toml", "[ports]\nextra = [\"API_PORT\"]\n")],
            vec![("devslot.toml", ""), ("compose.yaml", "services: {}\n")],
        ] {
            assert_eq!(
                setup_state(project(&files).path()),
                Some(SetupState::Ready),
                "{files:?}"
            );
        }
    }

    #[test]
    fn should_have_no_state_when_there_is_nothing_to_launch_or_to_set_up() {
        for files in [
            vec![("devslot.toml", "")],
            vec![("devslot.toml", "not toml [")],
            vec![("README.md", "")],
        ] {
            assert_eq!(setup_state(project(&files).path()), None, "{files:?}");
        }
    }

    #[test]
    fn should_render_a_configuration_that_reads_back_when_the_command_holds_quotes() {
        let command = "pnpm install && PORT=$WEB_PORT pnpm dev --title \"a 'b'\"";

        let text = render_config(Some(command), Some("WEB_PORT"));

        let config = ProjectConfig::from_text(&text).unwrap();
        assert_eq!(config.run.as_deref(), Some(command));
        assert_eq!(config.web_port.as_deref(), Some("WEB_PORT"));
        assert_eq!(config.extra_ports.names, ["WEB_PORT"]);
    }

    #[test]
    fn should_render_only_a_comment_when_there_is_neither_app_nor_web_port() {
        assert_eq!(render_config(None, None), COMPOSE_ONLY_CONFIG);
    }
}
