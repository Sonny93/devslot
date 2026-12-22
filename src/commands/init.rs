//! `ds init`: creates the `devslot.toml` of a repository that has none. It
//! changes no existing file, runs no code of the repository, calls no Docker
//! and writes nothing in git.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write as _};
use std::path::Path;

use crate::checkout::Checkout;
use crate::cli::args::InitArguments;
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::commands::machine::locate_checkout;
use crate::error::ToolError;
use crate::project_config::{CONFIG_FILE, ProjectConfig};
use crate::project_setup::{app_scripts, has_dev_compose, has_project_config, render_config};

const COMPOSE_ONLY_WARNING: &str = "ds: warning: no run key, so ds up only starts the compose services; if the project has an app, delete devslot.toml and run ds init again with --run";
const ALREADY_THERE: &str = "devslot.toml already exists here";

/// Writes the file the arguments describe, or says why it does not.
pub fn run_init(arguments: &InitArguments) -> Result<u8, ToolError> {
    let checkout = locate_checkout()?;
    let text = match planned_config(&checkout, arguments) {
        Ok(text) => text,
        Err(refusal) => return Ok(refuse(&refusal)),
    };
    let path = checkout.root.join(CONFIG_FILE);
    match create_new_file(&path, &text) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => return Ok(refuse(ALREADY_THERE)),
        Err(error) => return Ok(refuse(&format!("cannot write {CONFIG_FILE}: {error}"))),
    }
    if arguments.run.is_none() {
        eprintln!("{COMPOSE_ONLY_WARNING}");
    }
    write_stdout(&format!(
        "Wrote {}\nNext: commit {CONFIG_FILE} alone; ds init writes nothing in git.\n",
        path.display()
    ))?;
    Ok(exit_code::SUCCESS)
}

fn refuse(reason: &str) -> u8 {
    eprintln!("ds: error: {reason}; nothing was written");
    exit_code::ERROR
}

/// The text to write, checked by the loader that will read it, or why nothing
/// may be written.
fn planned_config(checkout: &Checkout, arguments: &InitArguments) -> Result<String, String> {
    refuse_existing_config(checkout)?;
    if arguments.run.is_none() {
        refuse_missing_run(&checkout.root)?;
    }
    let text = render_config(arguments.run.as_deref(), arguments.web_port.as_deref());
    ProjectConfig::from_text(&text).map_err(|error| error.to_string())?;
    Ok(text)
}

fn refuse_existing_config(checkout: &Checkout) -> Result<(), String> {
    if has_project_config(&checkout.root) {
        return Err(ALREADY_THERE.to_owned());
    }
    if checkout
        .main_root
        .as_deref()
        .is_some_and(has_project_config)
    {
        return Err(format!(
            "the main checkout already has {CONFIG_FILE}: commit it there if it is not, then git rebase <base> in this worktree"
        ));
    }
    Ok(())
}

fn refuse_missing_run(root: &Path) -> Result<(), String> {
    let scripts = app_scripts(root);
    if !scripts.is_empty() {
        return Err(format!(
            "package.json has a {} script: give the command that starts the app with --run",
            scripts.join(" and a ")
        ));
    }
    if !has_dev_compose(root) {
        return Err(
            "there is no compose file: give the command that starts the app with --run".to_owned(),
        );
    }
    Ok(())
}

fn create_new_file(path: &Path, text: &str) -> std::io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(text.as_bytes()).inspect_err(|_| {
        let _ = std::fs::remove_file(path);
    })
}
