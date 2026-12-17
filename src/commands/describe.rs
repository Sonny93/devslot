//! `ds describe`: write or read what this checkout's worktree is for, a
//! one-line description and the link of its ticket. The agent of the session
//! writes them; devslot stores them in the registry entry and never opens the
//! link.

use crate::cli::args::DescribeArguments;
use crate::cli::exit_code;
use crate::cli::output::write_stdout;
use crate::commands::machine::{Machine, locate_checkout};
use crate::commands::registering::LOCK_TIMEOUT;
use crate::error::ToolError;
use crate::registry::record::{RegistryChange, TicketChange};
use crate::worktree_note::{WorktreeNote, parse_description, parse_ticket};

const NOT_REGISTERED_MESSAGE: &str =
    "ds: error: this checkout is not registered; run ds up or ds run";
const NOT_FOUND_MESSAGE: &str = "ds: error: this checkout is no longer registered";

/// Writes what the arguments give, then prints the note of the checkout.
pub fn run_describe(arguments: &DescribeArguments) -> Result<u8, ToolError> {
    let change = match note_change_of(arguments) {
        Ok(change) => change,
        Err(message) => {
            eprintln!("ds: error: {message}");
            return Ok(exit_code::ERROR);
        }
    };
    let checkout = locate_checkout()?;
    let machine = Machine::from_process()?;
    let registry = machine.store.read()?;
    let Some(instance) = registry.find(&checkout.root) else {
        eprintln!("{NOT_REGISTERED_MESSAGE}");
        return Ok(exit_code::ERROR);
    };
    let note = match change {
        None => instance.note.clone(),
        Some(change) => {
            let root = checkout.root.clone();
            machine
                .store
                .locked(LOCK_TIMEOUT, |locked| {
                    locked.apply(&[RegistryChange::Describe {
                        path: root.clone(),
                        description: change.description,
                        ticket: change.ticket,
                    }])?;
                    Ok::<_, ToolError>(
                        locked
                            .registry()
                            .find(&root)
                            .map(|found| found.note.clone()),
                    )
                })?
                .map_or_else(
                    || {
                        eprintln!("{NOT_FOUND_MESSAGE}");
                        None
                    },
                    Some,
                )
                .unwrap_or_default()
        }
    };
    write_stdout(&render_note(&note))?;
    Ok(exit_code::SUCCESS)
}

struct NoteChange {
    description: Option<String>,
    ticket: TicketChange,
}

fn note_change_of(arguments: &DescribeArguments) -> Result<Option<NoteChange>, String> {
    let description = arguments
        .text
        .as_deref()
        .map(parse_description)
        .transpose()
        .map_err(|error| error.to_string())?;
    let ticket = match (&arguments.ticket, arguments.clear_ticket) {
        (Some(text), _) => {
            TicketChange::Set(parse_ticket(text).map_err(|error| error.to_string())?)
        }
        (None, true) => TicketChange::Clear,
        (None, false) => TicketChange::Keep,
    };
    if description.is_none() && ticket == TicketChange::Keep {
        return Ok(None);
    }
    Ok(Some(NoteChange {
        description,
        ticket,
    }))
}

/// The note as `ds describe` prints it: the description, then the ticket with
/// its domain.
pub fn render_note(note: &WorktreeNote) -> String {
    let description = note.description.as_deref().unwrap_or("(none)");
    let ticket = note.ticket.as_ref().map_or_else(
        || "(none)".to_owned(),
        |link| format!("{} ({})", link.url(), link.host()),
    );
    format!("Description: {description}\nTicket:      {ticket}\n")
}
