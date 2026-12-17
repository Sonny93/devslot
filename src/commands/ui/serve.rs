//! `ds internal ui-serve`: what the unit of the web interface runs. It binds the
//! loopback address only, records itself, and serves until systemd stops it.

use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::PathBuf;

use crate::app_unit::{SYSTEMD_RUN_VARIABLE, program_from};
use crate::cli::exit_code;
use crate::error::ToolError;
use crate::global_config::GlobalConfig;
use crate::paths::DevslotPaths;
use crate::ui_server::record::{ServerRecord, write_record};
use crate::ui_server::{Settings, serve};

const OWN_PROGRAM: &str = "/proc/self/exe";
const SYSTEMD_RUN: &str = "systemd-run";
const HOSTNAME_FILE: &str = "/proc/sys/kernel/hostname";
const DELETED_SUFFIX: &str = " (deleted)";
const MAX_MACHINE_NAME: usize = 64;
const UNKNOWN_MACHINE: &str = "this machine";

/// Binds the port of `[ui]` on `127.0.0.1` and serves until the process ends.
pub fn run_ui_serve() -> Result<u8, ToolError> {
    let paths = DevslotPaths::from_process()?;
    let global = GlobalConfig::load(&paths.config_file)?;
    let port = global.ui.port();
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let listener = match TcpListener::bind(address) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("ds: error: cannot listen on {address}: {error}");
            return Ok(exit_code::PORT_BUSY);
        }
    };
    let state_directory = paths.state_directory().to_path_buf();
    record_server(&paths, port);
    serve(&listener, settings(state_directory)?);
    Ok(exit_code::SUCCESS)
}

fn record_server(paths: &DevslotPaths, port: u16) {
    let state_directory = paths.state_directory();
    let written = ServerRecord::of_this_process(&paths.config_file, state_directory, port)
        .and_then(|record| write_record(state_directory, &record));
    if let Err(error) = written {
        eprintln!("ds: warning: cannot record the server: {error}");
    }
}

fn settings(state_directory: PathBuf) -> Result<Settings, ToolError> {
    Ok(Settings {
        program: PathBuf::from(OWN_PROGRAM),
        action_program: std::env::current_exe().map_err(ToolError::CurrentExecutable)?,
        systemd_run: PathBuf::from(program_from(SYSTEMD_RUN_VARIABLE, SYSTEMD_RUN)),
        state_directory,
        machine: machine_name(),
        own_uid: rustix::process::getuid().as_raw(),
        is_outdated,
    })
}

fn machine_name() -> String {
    let name: String = std::fs::read_to_string(HOSTNAME_FILE)
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || "-_.".contains(*character))
        .take(MAX_MACHINE_NAME)
        .collect();
    if name.is_empty() {
        UNKNOWN_MACHINE.to_owned()
    } else {
        name
    }
}

fn is_outdated() -> bool {
    std::fs::read_link(OWN_PROGRAM)
        .is_ok_and(|target| target.to_string_lossy().ends_with(DELETED_SUFFIX))
}
