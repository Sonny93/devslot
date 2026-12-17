//! `ds ui start`, `stop` and `status`: the local web interface, a server that
//! runs in its own systemd user unit and only while the user wants it.

pub mod serve;
mod start;
mod status;
mod stop;

use std::fmt::Write as _;
use std::path::PathBuf;

use crate::cli::args::UiAction;
use crate::error::ToolError;
use crate::global_config::GlobalConfig;
use crate::paths::DevslotPaths;
use crate::tunneler::TunnelerSetting;
use crate::ui_unit;

/// Runs one `ds ui` command.
pub fn run_ui(action: UiAction) -> Result<u8, ToolError> {
    let context = UiContext::load()?;
    match action {
        UiAction::Start => start::run_ui_start(&context),
        UiAction::Stop => stop::run_ui_stop(&context),
        UiAction::Status => status::run_ui_status(&context),
    }
}

/// What the three commands need to know.
pub struct UiContext {
    paths: DevslotPaths,
    port: u16,
    unit: String,
    tunneler_host: Option<String>,
}

impl UiContext {
    fn load() -> Result<Self, ToolError> {
        let paths = DevslotPaths::from_process()?;
        let global = GlobalConfig::load(&paths.config_file)?;
        let tunneler_host = match &global.tunneler {
            TunnelerSetting::Host(host) => Some(host.as_str().to_owned()),
            TunnelerSetting::NotSet | TunnelerSetting::Invalid { .. } => None,
        };
        Ok(Self {
            unit: ui_unit::unit_name(paths.state_directory()),
            port: global.ui.port(),
            tunneler_host,
            paths,
        })
    }

    fn state_directory(&self) -> PathBuf {
        self.paths.state_directory().to_path_buf()
    }

    fn address_lines(&self) -> String {
        let mut text = format!("{}\n", ui_unit::url(self.port));
        if let Some(host) = &self.tunneler_host {
            let _ = writeln!(text, "tunneler devslot-ui {host}");
        }
        text
    }
}
