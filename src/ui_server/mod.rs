//! The web interface server: a small HTTP server on `127.0.0.1` that answers
//! with the page, and runs a fixed `ds` command per route. Nothing from a
//! request reaches a command line except an instance name and a digest, both
//! validated on the raw path.

pub mod action_files;
mod actions;
mod assets;
mod command;
mod finished_reply;
mod gate;
mod guard;
mod output;
mod peer;
mod reads;
pub mod record;
mod reply;
mod request;
pub mod routes;
mod single_flight;
mod state;
pub mod wrapper;

use std::io::Read;
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use gate::Gate;
use guard::{Rejection, check_api, check_host, is_api_target};
use reply::Reply;
use request::{ReadFailure, Request, read_request};
use routes::{Route, RouteError, route};
use single_flight::SingleFlight;

/// The most connections served at once.
pub const MAX_CONNECTIONS: usize = 16;
/// The most read commands run at once.
pub const MAX_COMMANDS: usize = 4;
/// The most actions run at once, counted apart from the reads so that a long
/// action never keeps the page from reading the state.
pub const MAX_ACTIONS: usize = 4;
/// The longest a read command may run.
pub const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// The longest a removal preview may run. The command spends up to about
/// 80 s in git before it answers when git hangs (its own budgets add up), so
/// the usual read limit would cut a preview that was about to answer.
pub const REMOVAL_PREVIEW_TIMEOUT: Duration = Duration::from_secs(100);

const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const DRAIN_TIMEOUT: Duration = Duration::from_millis(300);
const DRAIN_LIMIT_BYTES: usize = 256 * 1024;

/// What the server needs from the process that starts it.
pub struct Settings {
    /// The program that reads run: `ds` itself.
    pub program: PathBuf,
    /// The path the transient scope of an action runs: `ds` itself, by name.
    pub action_program: PathBuf,
    /// The `systemd-run` program.
    pub systemd_run: PathBuf,
    /// The state folder of devslot.
    pub state_directory: PathBuf,
    /// The name of the machine, shown in the banner.
    pub machine: String,
    /// The user the server runs as: the only one it answers.
    pub own_uid: u32,
    /// Whether the running binary was replaced on disk.
    pub is_outdated: fn() -> bool,
}

/// What every connection shares.
pub struct Shared {
    settings: Settings,
    commands: Arc<Gate>,
    actions: Arc<Gate>,
    listings: SingleFlight<state::Listing>,
}

/// Serves `listener` until the process ends.
pub fn serve(listener: &TcpListener, settings: Settings) {
    let shared = Arc::new(Shared {
        settings,
        commands: Gate::new(MAX_COMMANDS),
        actions: Gate::new(MAX_ACTIONS),
        listings: SingleFlight::new(),
    });
    let connections = Gate::new(MAX_CONNECTIONS);
    for stream in listener.incoming().flatten() {
        let Some(permit) = connections.try_acquire() else {
            refuse_busy(stream);
            continue;
        };
        let shared = Arc::clone(&shared);
        let spawned = thread::Builder::new()
            .name("ui-connection".to_owned())
            .spawn(move || {
                handle(stream, &shared);
                drop(permit);
            });
        drop(spawned);
    }
}

fn refuse_busy(mut stream: TcpStream) {
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
    let _ = Reply::error(429, "busy").write_to(&mut stream);
}

fn handle(mut stream: TcpStream, shared: &Shared) {
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
    if let Some(reply) = refusal_for_peer(&stream, shared) {
        let _ = reply.write_to(&mut stream);
        return;
    }
    let reply = match read_request(&mut stream) {
        Ok(request) => answer(&request, shared),
        Err(ReadFailure::TooLarge) => Reply::error(413, "too_large"),
        Err(ReadFailure::Malformed) => Reply::error(400, "bad_request"),
        Err(ReadFailure::Gone) => return,
    };
    finish(stream, &reply);
}

fn refusal_for_peer(stream: &TcpStream, shared: &Shared) -> Option<Reply> {
    let (Ok(client), Ok(server)) = (stream.peer_addr(), stream.local_addr()) else {
        return Some(Reply::error(403, "forbidden_peer"));
    };
    if peer::is_same_user(client, server, shared.settings.own_uid) {
        return None;
    }
    Some(Reply::error(403, "forbidden_peer"))
}

fn finish(mut stream: TcpStream, reply: &Reply) {
    if reply.write_to(&mut stream).is_err() {
        return;
    }
    let _ = stream.shutdown(Shutdown::Write);
    drain(&mut stream);
}

fn drain(stream: &mut TcpStream) {
    let deadline = Instant::now() + DRAIN_TIMEOUT;
    let mut buffer = [0_u8; 4096];
    let mut total = 0;
    while total < DRAIN_LIMIT_BYTES {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() || stream.set_read_timeout(Some(remaining)).is_err() {
            return;
        }
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(count) => total += count,
        }
    }
}

/// The answer to a parsed request. The checks run in a fixed order: method,
/// `Host`, the `/api` headers, then the route.
pub fn answer(request: &Request, shared: &Shared) -> Reply {
    if !matches!(request.method.as_str(), "GET" | "POST") {
        return Reply::error(405, "method_not_allowed");
    }
    if let Err(rejection) = check_request(request) {
        return Reply::rejection(rejection);
    }
    match route(&request.method, &request.target) {
        Ok(route) => dispatch(route, shared),
        Err(error) => reply_for_route_error(error),
    }
}

fn check_request(request: &Request) -> Result<(), Rejection> {
    check_host(request)?;
    if is_api_target(&request.target) {
        check_api(request)?;
    }
    Ok(())
}

fn dispatch(route: Route, shared: &Shared) -> Reply {
    match route {
        Route::Asset(asset) => assets::reply_for(asset),
        Route::State => state::reply(shared),
        Route::Read(kind, instance) => reads::reply(shared, kind, &instance),
        Route::Act(request) => actions::reply(shared, &request),
    }
}

fn reply_for_route_error(error: RouteError) -> Reply {
    match error {
        RouteError::BadRequest => Reply::error(400, "bad_request"),
        RouteError::InvalidName => Reply::error(400, "invalid_name"),
        RouteError::NotFound => Reply::error(404, "not_found"),
        RouteError::MethodNotAllowed => Reply::error(405, "method_not_allowed"),
    }
}
