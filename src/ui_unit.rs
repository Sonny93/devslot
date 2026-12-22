//! The systemd unit of the web interface server, and its address.

use std::path::Path;

use sha2::{Digest, Sha256};

use crate::app_unit::hex;
use crate::global_config::GlobalConfig;
use crate::paths::{DevslotPaths, PathVariables};
use crate::ui_setting::DEFAULT_UI_PORT;

const UI_UNIT: &str = "devslot-ui";
const UNIT_SUFFIX: &str = ".service";
const HASH_CHARACTERS: usize = 8;
const HOME_VARIABLE: &str = "HOME";

/// The unit of the server for the devslot state folder `state_directory`:
/// `devslot-ui.service` for the default folder, else the unit with the start of
/// the SHA-256 of the folder in its name, so an isolated state (a test, a
/// sandbox) never shares a unit with the real server. The port comes from the
/// configuration, so a sandbox sets its own `[ui] port`.
pub fn unit_name(state_directory: &Path) -> String {
    scoped_unit_name(UI_UNIT, state_directory)
}

/// `<base>.service` for the default state folder, else the unit of `base` for
/// this folder only.
pub fn scoped_unit_name(base: &str, state_directory: &Path) -> String {
    if is_default_state_directory(state_directory) {
        return format!("{base}{UNIT_SUFFIX}");
    }
    let digest = Sha256::digest(state_directory.as_os_str().as_encoded_bytes());
    let hash: String = hex(&digest).chars().take(HASH_CHARACTERS).collect();
    format!("{base}-{hash}{UNIT_SUFFIX}")
}

/// Whether `state_directory` is where devslot keeps its state when
/// `XDG_STATE_HOME` is not set.
pub fn is_default_state_directory(state_directory: &Path) -> bool {
    let variables = PathVariables {
        config_home: None,
        state_home: None,
        home: std::env::var_os(HOME_VARIABLE),
    };
    DevslotPaths::from_variables(&variables)
        .is_ok_and(|paths| paths.state_directory() == state_directory)
}

/// The port of the real server: the one set in the configuration of the
/// default folders, else the default port.
pub fn default_port() -> u16 {
    let variables = PathVariables {
        config_home: None,
        state_home: None,
        home: std::env::var_os(HOME_VARIABLE),
    };
    DevslotPaths::from_variables(&variables)
        .ok()
        .and_then(|paths| GlobalConfig::load(&paths.config_file).ok())
        .map_or(DEFAULT_UI_PORT, |global| global.ui.port())
}

/// The address of the interface on `port`, as the user types it.
pub fn url(port: u16) -> String {
    format!("http://localhost:{port}")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn should_give_a_stable_unit_name_that_differs_for_another_state_folder() {
        let first = unit_name(&PathBuf::from("/tmp/a/devslot"));
        let second = unit_name(&PathBuf::from("/tmp/b/devslot"));

        assert_eq!(first, unit_name(&PathBuf::from("/tmp/a/devslot")));
        assert_ne!(first, second);
        assert!(first.starts_with("devslot-ui-") && first.ends_with(".service"));
        assert_eq!(first.len(), "devslot-ui-.service".len() + 8);
    }

    #[test]
    fn should_print_the_address_with_localhost() {
        assert_eq!(url(19999), "http://localhost:19999");
    }
}
