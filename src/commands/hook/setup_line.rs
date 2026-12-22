//! The session start line of a repository to set up. Only files and the
//! registry are read: no Docker, no network, no git call of its own.

use std::path::Path;

use crate::checkout::Checkout;
use crate::global_config::{GlobalConfig, home_from_environment};
use crate::project_setup::{has_project_config, is_setup_missing};
use crate::registry::record::Registry;

pub(super) const SETUP_LINE: &str = "this repository is not set up for devslot. When you have to start its app or give its address, first run ds doctor and propose the setup it shows to the user, once in this session; if they decline, start the app the project's own way. Never give the user an SSH tunnel to run by hand. To stop this proposal for good, the user runs ds rm in the main checkout (it also deletes the data of the instance of that checkout, when it has one).";

/// The line, unless the checkout is set up, shows no app, or the user said no:
/// `ds rm` in the main checkout or `[auto] exclude`.
pub(super) fn setup_line_of(
    checkout: &Checkout,
    registry: &Registry,
    global: &GlobalConfig,
) -> Option<&'static str> {
    if !checkout.is_git {
        return None;
    }
    let main_root: &Path = checkout.main_root.as_deref().unwrap_or(&checkout.root);
    if has_project_config(main_root) || registry.is_opted_out(main_root) {
        return None;
    }
    let home = home_from_environment();
    let is_excluded = [checkout.root.as_path(), main_root]
        .iter()
        .any(|root| global.auto.excludes(root, home.as_deref()));
    if is_excluded || !is_setup_missing(&checkout.root) {
        return None;
    }
    Some(SETUP_LINE)
}
