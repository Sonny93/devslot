//! The environment of the services `ds` starts for itself, so that they see
//! the same folders, Docker and programs as the command that started them.

use std::path::{Path, PathBuf};

use crate::app_unit::{PathSources, UnitManager, mise_data_directory_from_environment};
use crate::global_config::GlobalConfig;

const FORWARDED_VARIABLES: [&str; 8] = [
    "XDG_CONFIG_HOME",
    "XDG_STATE_HOME",
    "DEVSLOT_DOCKER",
    "DOCKER_HOST",
    "DOCKER_CONTEXT",
    "DEVSLOT_SYSTEMD_RUN",
    "DEVSLOT_SYSTEMCTL",
    "DEVSLOT_JOURNALCTL",
];

/// The variables of this process such a service needs, and a `PATH` that finds
/// git and Docker.
pub fn service_environment(manager: &dyn UnitManager, config_file: &Path) -> Vec<(String, String)> {
    let mut environment: Vec<(String, String)> = FORWARDED_VARIABLES
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), std::env::var(name).ok()?)))
        .collect();
    environment.push(("PATH".to_owned(), service_path(manager, config_file)));
    environment
}

fn service_path(manager: &dyn UnitManager, config_file: &Path) -> String {
    let global = GlobalConfig::load(config_file).unwrap_or_default();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mise_data_directory = mise_data_directory_from_environment();
    let manager_path = manager.manager_path();
    PathSources {
        configured: global.app.path.as_deref(),
        home: home.as_deref(),
        mise_data_directory: mise_data_directory.as_deref(),
        manager_path: manager_path.as_deref(),
    }
    .resolve(Path::is_dir)
}
