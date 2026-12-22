//! The routes of the server and the fixed `ds` command behind each one. The
//! only parts of a request that reach a command line are an instance name or a
//! folder identifier, and a removal digest, all validated here on the raw path
//! segment.

const MAX_NAME_LENGTH: usize = 255;
const DIGEST_LENGTH: usize = 16;
const LOG_LINES: &str = "200";
/// Marks the key of a folder asked by its identifier: an instance name holds
/// no dot, so the two never meet.
const CHECKOUT_PREFIX: &str = "checkout.";

/// A page or file the server holds, by its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asset {
    /// `/`.
    Page,
    /// `/assets/app.css`.
    Stylesheet,
    /// `/assets/app.js`.
    Script,
}

/// A read of one instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadKind {
    /// The last lines of the app log.
    Logs,
    /// What removing the instance would do.
    Removal,
}

/// A change to one instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionKind {
    /// Start the services and the app.
    Start,
    /// Restart the app.
    Restart,
    /// Stop the app only.
    Stop,
    /// Stop the app and the services.
    StopAll,
    /// Remove the worktree, when the digest still matches what was shown.
    Remove {
        /// The 16 hex digits of the removal plan.
        digest: String,
    },
}

/// An action on an instance or a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionRequest {
    /// The instance name, or `checkout.<identifier>`, validated.
    pub instance: String,
    /// What to do to it.
    pub kind: ActionKind,
}

/// What a request asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    /// An embedded file.
    Asset(Asset),
    /// The listing of the machine.
    State,
    /// A read of one instance or folder, by its key.
    Read(ReadKind, String),
    /// A change to one instance.
    Act(ActionRequest),
}

/// Why a request has no route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteError {
    /// A query string, or a digest that is not 16 hex digits: 400 `bad_request`.
    BadRequest,
    /// An instance name outside the pattern: 400 `invalid_name`.
    InvalidName,
    /// No such route: 404.
    NotFound,
    /// The route exists for another method: 405.
    MethodNotAllowed,
}

impl ActionKind {
    /// The word the wrapper `ds internal ui-action` is given.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Restart => "restart",
            Self::Stop => "stop",
            Self::StopAll => "stop-all",
            Self::Remove { .. } => "remove",
        }
    }

    /// The kind named by `label`, with the digest `remove` needs.
    pub fn parse(label: &str, digest: Option<&str>) -> Option<Self> {
        match (label, digest) {
            ("start", None) => Some(Self::Start),
            ("restart", None) => Some(Self::Restart),
            ("stop", None) => Some(Self::Stop),
            ("stop-all", None) => Some(Self::StopAll),
            ("remove", Some(digest)) if is_valid_digest(digest) => Some(Self::Remove {
                digest: digest.to_owned(),
            }),
            _ => None,
        }
    }

    /// Whether the action exists for `key`: a folder without instance is only
    /// ever removed.
    pub fn applies_to(&self, key: &str) -> bool {
        is_valid_name(key) || (is_checkout_key(key) && matches!(self, Self::Remove { .. }))
    }

    /// The arguments of the `ds` command, after the program name.
    pub fn command(&self, key: &str) -> Vec<String> {
        let target = target_argument(key);
        match self {
            Self::Start => vec!["up".to_owned(), target],
            Self::Restart => vec!["restart".to_owned(), target],
            Self::Stop => vec!["down".to_owned(), "--app-only".to_owned(), target],
            Self::StopAll => vec!["down".to_owned(), target],
            Self::Remove { digest } => vec![
                "worktree".to_owned(),
                "rm".to_owned(),
                target,
                format!("--expect={digest}"),
                "--yes".to_owned(),
                "--json".to_owned(),
            ],
        }
    }

    /// Whether the command prints the JSON object the envelope carries as `result`.
    pub const fn prints_json(&self) -> bool {
        matches!(self, Self::Remove { .. })
    }
}

impl ReadKind {
    /// The arguments of the `ds` command, after the program name.
    pub fn command(self, key: &str) -> Vec<String> {
        let target = target_argument(key);
        match self {
            Self::Logs => vec![
                "logs".to_owned(),
                "-n".to_owned(),
                LOG_LINES.to_owned(),
                target,
            ],
            Self::Removal => vec![
                "worktree".to_owned(),
                "rm".to_owned(),
                target,
                "--dry-run".to_owned(),
                "--json".to_owned(),
            ],
        }
    }
}

/// The arguments of `ds ls --json`.
pub fn state_command() -> Vec<String> {
    vec!["ls".to_owned(), "--json".to_owned()]
}

fn target_argument(key: &str) -> String {
    match key.strip_prefix(CHECKOUT_PREFIX) {
        Some(id) => format!("--id={id}"),
        None => format!("--instance={key}"),
    }
}

fn is_checkout_key(key: &str) -> bool {
    key.strip_prefix(CHECKOUT_PREFIX)
        .is_some_and(is_valid_checkout_id)
}

/// Whether `key` is an instance name, or names a folder by its identifier.
pub fn is_valid_key(key: &str) -> bool {
    is_valid_name(key) || is_checkout_key(key)
}

/// Whether `text` is the identifier of a folder: 16 lowercase hex digits.
fn is_valid_checkout_id(text: &str) -> bool {
    is_valid_digest(text)
}

/// Whether `name` is `[a-z0-9][a-z0-9_-]{0,254}`.
pub fn is_valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let Some(first) = bytes.first() else {
        return false;
    };
    bytes.len() <= MAX_NAME_LENGTH
        && (first.is_ascii_lowercase() || first.is_ascii_digit())
        && bytes.iter().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
}

/// Whether `text` is 16 lowercase hex digits.
pub fn is_valid_digest(text: &str) -> bool {
    text.len() == DIGEST_LENGTH
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// The route of a request, from its method and its raw target.
pub fn route(method: &str, target: &str) -> Result<Route, RouteError> {
    if target.contains('?') {
        return Err(RouteError::BadRequest);
    }
    let is_post = match method {
        "GET" => false,
        "POST" => true,
        _ => return Err(RouteError::MethodNotAllowed),
    };
    let path = target.strip_prefix('/').ok_or(RouteError::NotFound)?;
    let segments: Vec<&str> = path.split('/').collect();
    match segments.as_slice() {
        [""] => allow_get(is_post, Route::Asset(Asset::Page)),
        ["assets", "app.css"] => allow_get(is_post, Route::Asset(Asset::Stylesheet)),
        ["assets", "app.js"] => allow_get(is_post, Route::Asset(Asset::Script)),
        ["api", "state"] => allow_get(is_post, Route::State),
        ["api", "instances", name, rest @ ..] => instance_route(is_post, name, rest),
        ["api", "checkouts", id, rest @ ..] => checkout_route(is_post, id, rest),
        _ => Err(RouteError::NotFound),
    }
}

fn allow_get(is_post: bool, route: Route) -> Result<Route, RouteError> {
    if is_post {
        return Err(RouteError::MethodNotAllowed);
    }
    Ok(route)
}

/// A folder without instance has its removal and nothing else.
fn checkout_route(is_post: bool, id: &str, rest: &[&str]) -> Result<Route, RouteError> {
    if !is_valid_checkout_id(id) {
        return Err(RouteError::InvalidName);
    }
    match rest {
        ["removal" | "remove", ..] => {
            instance_route_of(is_post, &format!("{CHECKOUT_PREFIX}{id}"), rest)
        }
        _ => Err(RouteError::NotFound),
    }
}

fn instance_route(is_post: bool, name: &str, rest: &[&str]) -> Result<Route, RouteError> {
    if !is_valid_name(name) {
        return Err(RouteError::InvalidName);
    }
    instance_route_of(is_post, name, rest)
}

/// The route below `key`, which is valid.
fn instance_route_of(is_post: bool, key: &str, rest: &[&str]) -> Result<Route, RouteError> {
    let instance = key.to_owned();
    let action = |kind| {
        if is_post {
            Ok(Route::Act(ActionRequest {
                instance: instance.clone(),
                kind,
            }))
        } else {
            Err(RouteError::MethodNotAllowed)
        }
    };
    let read = |kind| allow_get(is_post, Route::Read(kind, instance.clone()));
    match rest {
        ["start"] => action(ActionKind::Start),
        ["restart"] => action(ActionKind::Restart),
        ["stop"] => action(ActionKind::Stop),
        ["stop-all"] => action(ActionKind::StopAll),
        ["logs"] => read(ReadKind::Logs),
        ["removal"] => read(ReadKind::Removal),
        ["remove", digest] if is_valid_digest(digest) => action(ActionKind::Remove {
            digest: (*digest).to_owned(),
        }),
        ["remove", _] => Err(RouteError::BadRequest),
        _ => Err(RouteError::NotFound),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const DIGEST: &str = "0123456789abcdef";

    fn strings(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| (*part).to_owned()).collect()
    }

    fn command_of(method: &str, target: &str) -> Vec<String> {
        match route(method, target).unwrap() {
            Route::Act(request) => request.kind.command(&request.instance),
            Route::Read(kind, instance) => kind.command(&instance),
            Route::State => state_command(),
            Route::Asset(_) => Vec::new(),
        }
    }

    #[test]
    fn should_map_each_route_to_its_exact_command() {
        let table = [
            ("GET", "/api/state".to_owned(), strings(&["ls", "--json"])),
            (
                "POST",
                "/api/instances/app-1/start".to_owned(),
                strings(&["up", "--instance=app-1"]),
            ),
            (
                "POST",
                "/api/instances/app-1/restart".to_owned(),
                strings(&["restart", "--instance=app-1"]),
            ),
            (
                "POST",
                "/api/instances/app-1/stop".to_owned(),
                strings(&["down", "--app-only", "--instance=app-1"]),
            ),
            (
                "POST",
                "/api/instances/app-1/stop-all".to_owned(),
                strings(&["down", "--instance=app-1"]),
            ),
            (
                "GET",
                "/api/instances/app-1/logs".to_owned(),
                strings(&["logs", "-n", "200", "--instance=app-1"]),
            ),
            (
                "GET",
                "/api/instances/app-1/removal".to_owned(),
                strings(&["worktree", "rm", "--instance=app-1", "--dry-run", "--json"]),
            ),
            (
                "POST",
                format!("/api/instances/app-1/remove/{DIGEST}"),
                strings(&[
                    "worktree",
                    "rm",
                    "--instance=app-1",
                    "--expect=0123456789abcdef",
                    "--yes",
                    "--json",
                ]),
            ),
        ];

        for (method, target, expected) in table {
            assert_eq!(command_of(method, &target), expected, "{method} {target}");
        }
    }

    #[test]
    fn should_address_a_folder_by_its_identifier_apart_from_instance_names() {
        let preview = command_of("GET", "/api/checkouts/0123456789abcdef/removal");
        let removal = command_of("POST", &format!("/api/checkouts/{DIGEST}/remove/{DIGEST}"));
        let instance = command_of("GET", "/api/instances/0123456789abcdef/removal");

        assert_eq!(
            preview,
            strings(&[
                "worktree",
                "rm",
                "--id=0123456789abcdef",
                "--dry-run",
                "--json"
            ])
        );
        assert_eq!(removal[2], "--id=0123456789abcdef");
        assert_eq!(instance[2], "--instance=0123456789abcdef");
    }

    #[test]
    fn should_offer_nothing_but_the_removal_of_a_folder() {
        for target in [
            "/api/checkouts/0123456789abcdef/start",
            "/api/checkouts/0123456789abcdef/logs",
            "/api/checkouts/0123456789abcdef",
        ] {
            assert_eq!(route("POST", target), Err(RouteError::NotFound), "{target}");
        }
        for id in [
            "app-1",
            "0123456789ABCDEF",
            "--force",
            "checkout.0123456789abcdef",
        ] {
            let target = format!("/api/checkouts/{id}/removal");
            assert_eq!(route("GET", &target), Err(RouteError::InvalidName), "{id}");
        }
        assert!(!ActionKind::Start.applies_to("checkout.0123456789abcdef"));
    }

    #[test]
    fn should_never_pass_force_to_a_command() {
        let kinds = [
            ActionKind::Start,
            ActionKind::Restart,
            ActionKind::Stop,
            ActionKind::StopAll,
            ActionKind::Remove {
                digest: DIGEST.to_owned(),
            },
        ];

        for kind in kinds {
            for key in ["a", "checkout.0123456789abcdef"] {
                let command = kind.command(key);
                assert!(
                    !command.iter().any(|argument| argument.contains("force")),
                    "{command:?}"
                );
            }
        }
    }

    #[test]
    fn should_refuse_a_name_outside_the_pattern_before_anything_else() {
        for name in [
            "..",
            "--force",
            "%2D%2Dforce",
            "-a",
            "_a",
            "A",
            "a.b",
            "",
            "a b",
        ] {
            let target = format!("/api/instances/{name}/start");
            assert_eq!(
                route("POST", &target),
                Err(RouteError::InvalidName),
                "{name}"
            );
        }
        assert_eq!(
            route("POST", "/api/instances/../x"),
            Err(RouteError::InvalidName)
        );
    }

    #[test]
    fn should_accept_the_longest_name_and_refuse_one_more_character() {
        let longest = format!("a{}", "b".repeat(254));
        let too_long = format!("{longest}c");

        assert!(is_valid_name(&longest));
        assert!(!is_valid_name(&too_long));
    }

    #[test]
    fn should_refuse_a_query_string_even_on_an_unknown_route() {
        assert_eq!(route("GET", "/api/state?x=1"), Err(RouteError::BadRequest));
        assert_eq!(route("GET", "/nothing?"), Err(RouteError::BadRequest));
    }

    #[test]
    fn should_refuse_a_digest_that_is_not_sixteen_lowercase_hex_digits() {
        for digest in [
            "0123456789abcde",
            "0123456789abcdef0",
            "0123456789ABCDEF",
            "--force--force--",
            "..%2Fx",
        ] {
            let target = format!("/api/instances/a/remove/{digest}");
            assert_eq!(
                route("POST", &target),
                Err(RouteError::BadRequest),
                "{digest}"
            );
        }
    }

    #[test]
    fn should_not_route_a_digest_that_climbs_out_of_its_segment() {
        assert_eq!(
            route("POST", "/api/instances/a/remove/../x"),
            Err(RouteError::NotFound)
        );
    }

    #[test]
    fn should_answer_405_for_the_wrong_method_and_404_for_an_unknown_route() {
        assert_eq!(
            route("GET", "/api/instances/a/start"),
            Err(RouteError::MethodNotAllowed)
        );
        assert_eq!(
            route("POST", "/api/state"),
            Err(RouteError::MethodNotAllowed)
        );
        assert_eq!(route("POST", "/"), Err(RouteError::MethodNotAllowed));
        assert_eq!(
            route("OPTIONS", "/api/state"),
            Err(RouteError::MethodNotAllowed)
        );
        assert_eq!(
            route("DELETE", "/nowhere"),
            Err(RouteError::MethodNotAllowed)
        );
        assert_eq!(route("GET", "/nowhere"), Err(RouteError::NotFound));
        assert_eq!(route("GET", "/api/state/"), Err(RouteError::NotFound));
        assert_eq!(
            route("GET", "/api/instances/a/nowhere"),
            Err(RouteError::NotFound)
        );
    }

    #[test]
    fn should_serve_the_page_and_its_two_files() {
        assert_eq!(route("GET", "/"), Ok(Route::Asset(Asset::Page)));
        assert_eq!(
            route("GET", "/assets/app.css"),
            Ok(Route::Asset(Asset::Stylesheet))
        );
        assert_eq!(
            route("GET", "/assets/app.js"),
            Ok(Route::Asset(Asset::Script))
        );
    }

    #[test]
    fn should_serve_no_other_asset() {
        for target in [
            "/assets/other.js",
            "/assets/state.js",
            "/assets/app.js/",
            "/assets/../app.js",
            "/index.html",
        ] {
            assert_eq!(route("GET", target), Err(RouteError::NotFound), "{target}");
        }
    }

    #[test]
    fn should_read_back_a_label_the_wrapper_is_given() {
        assert_eq!(ActionKind::parse("start", None), Some(ActionKind::Start));
        assert_eq!(
            ActionKind::parse("stop-all", None),
            Some(ActionKind::StopAll)
        );
        assert_eq!(
            ActionKind::parse("remove", Some(DIGEST)),
            Some(ActionKind::Remove {
                digest: DIGEST.to_owned()
            })
        );
        assert_eq!(ActionKind::parse("remove", None), None);
        assert_eq!(ActionKind::parse("remove", Some("bad")), None);
        assert_eq!(ActionKind::parse("start", Some(DIGEST)), None);
        assert_eq!(ActionKind::parse("rm", None), None);
    }
}
