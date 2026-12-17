//! The checks that keep a web page from driving the server: the `Host` of
//! the request (against DNS rebinding) and, for `/api`, a custom header, the
//! `Origin` and `Sec-Fetch-Site` (against cross-site requests).

use super::request::Request;

const ALLOWED_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];
const API_HEADER: &str = "x-devslot-ui";
const API_HEADER_VALUE: &str = "1";
const ALLOWED_FETCH_SITES: [&str; 2] = ["same-origin", "none"];
const MAX_PORT_DIGITS: usize = 5;

/// A request the server refuses: the HTTP status and the error code of the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rejection {
    /// The HTTP status.
    pub status: u16,
    /// The `error` field of the envelope.
    pub error: &'static str,
}

const FORBIDDEN_HOST: Rejection = Rejection {
    status: 403,
    error: "forbidden_host",
};
const MISSING_HEADER: Rejection = Rejection {
    status: 403,
    error: "missing_header",
};
const FORBIDDEN_ORIGIN: Rejection = Rejection {
    status: 403,
    error: "forbidden_origin",
};

/// Whether `target` is an `/api` path: the ones that need the extra checks.
pub fn is_api_target(target: &str) -> bool {
    target == "/api" || target.starts_with("/api/")
}

/// Refuses a `Host` that is not the machine itself, on any port.
pub fn check_host(request: &Request) -> Result<(), Rejection> {
    let host = request.header("host").ok_or(FORBIDDEN_HOST)?;
    if is_local_host(host) {
        return Ok(());
    }
    Err(FORBIDDEN_HOST)
}

fn is_local_host(host: &str) -> bool {
    let name = match host.rsplit_once(':') {
        Some((name, port)) if !host.ends_with(']') => {
            if !is_port(port) {
                return false;
            }
            name
        }
        _ => host,
    };
    ALLOWED_HOSTS
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(name))
}

fn is_port(text: &str) -> bool {
    (1..=MAX_PORT_DIGITS).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// The checks of every `/api` request: the header, then the origin of the
/// page that sent it.
pub fn check_api(request: &Request) -> Result<(), Rejection> {
    if request.header(API_HEADER) != Some(API_HEADER_VALUE) {
        return Err(MISSING_HEADER);
    }
    check_origin(request)?;
    check_fetch_site(request)
}

fn check_origin(request: &Request) -> Result<(), Rejection> {
    let host = request.header("host").ok_or(FORBIDDEN_HOST)?;
    match request.header("origin") {
        Some(origin) if origin == format!("http://{host}") => Ok(()),
        Some(_) => Err(FORBIDDEN_ORIGIN),
        None if request.method == "POST" => Err(FORBIDDEN_ORIGIN),
        None => Ok(()),
    }
}

fn check_fetch_site(request: &Request) -> Result<(), Rejection> {
    match request.header("sec-fetch-site") {
        Some(site) if !ALLOWED_FETCH_SITES.contains(&site) => Err(FORBIDDEN_ORIGIN),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use std::fmt::Write as _;

    use super::super::request::{Parsed, parse};
    use super::*;

    fn request(method: &str, headers: &[(&str, &str)]) -> Request {
        let mut text = format!("{method} /api/state HTTP/1.1\r\n");
        for (name, value) in headers {
            let _ = write!(text, "{name}: {value}\r\n");
        }
        text.push_str("\r\n");
        match parse(text.as_bytes()) {
            Parsed::Complete(request) => request,
            other => panic!("not a request: {other:?}"),
        }
    }

    #[test]
    fn should_accept_the_loopback_names_on_any_port() {
        for host in [
            "localhost",
            "localhost:19999",
            "127.0.0.1:1",
            "[::1]:8080",
            "LOCALHOST",
        ] {
            assert_eq!(
                check_host(&request("GET", &[("Host", host)])),
                Ok(()),
                "{host}"
            );
        }
    }

    #[test]
    fn should_refuse_any_other_host_or_none() {
        for host in [
            "evil.test",
            "localhost.evil.test",
            "127.0.0.1.evil.test:80",
            "localhost:",
            "localhost:abc",
            "0.0.0.0",
            "",
        ] {
            assert_eq!(
                check_host(&request("GET", &[("Host", host)])),
                Err(FORBIDDEN_HOST),
                "{host}"
            );
        }
        assert_eq!(check_host(&request("GET", &[])), Err(FORBIDDEN_HOST));
    }

    #[test]
    fn should_refuse_an_api_request_without_the_header() {
        let get = request("GET", &[("Host", "localhost")]);
        let wrong = request("GET", &[("Host", "localhost"), ("X-Devslot-UI", "0")]);

        assert_eq!(check_api(&get), Err(MISSING_HEADER));
        assert_eq!(check_api(&wrong), Err(MISSING_HEADER));
    }

    #[test]
    fn should_require_an_origin_equal_to_the_host_on_a_post() {
        let base = [("Host", "localhost:19999"), ("X-Devslot-UI", "1")];
        let without = request("POST", &base);
        let other = request("POST", &[base[0], base[1], ("Origin", "http://evil.test")]);
        let good = request(
            "POST",
            &[base[0], base[1], ("Origin", "http://localhost:19999")],
        );

        assert_eq!(check_api(&without), Err(FORBIDDEN_ORIGIN));
        assert_eq!(check_api(&other), Err(FORBIDDEN_ORIGIN));
        assert_eq!(check_api(&good), Ok(()));
    }

    #[test]
    fn should_accept_a_get_without_origin_and_refuse_one_with_another_origin() {
        let base = [("Host", "localhost"), ("X-Devslot-UI", "1")];
        let without = request("GET", &base);
        let other = request("GET", &[base[0], base[1], ("Origin", "null")]);

        assert_eq!(check_api(&without), Ok(()));
        assert_eq!(check_api(&other), Err(FORBIDDEN_ORIGIN));
    }

    #[test]
    fn should_refuse_a_cross_site_fetch_and_accept_same_origin_or_none() {
        let base = [("Host", "localhost"), ("X-Devslot-UI", "1")];
        let cross = request("GET", &[base[0], base[1], ("Sec-Fetch-Site", "cross-site")]);
        let same_site = request("GET", &[base[0], base[1], ("Sec-Fetch-Site", "same-site")]);
        let same = request(
            "GET",
            &[base[0], base[1], ("Sec-Fetch-Site", "same-origin")],
        );
        let none = request("GET", &[base[0], base[1], ("Sec-Fetch-Site", "none")]);

        assert_eq!(check_api(&cross), Err(FORBIDDEN_ORIGIN));
        assert_eq!(check_api(&same_site), Err(FORBIDDEN_ORIGIN));
        assert_eq!(check_api(&same), Ok(()));
        assert_eq!(check_api(&none), Ok(()));
    }

    #[test]
    fn should_tell_api_paths_from_the_others() {
        assert!(is_api_target("/api/state"));
        assert!(is_api_target("/api"));
        assert!(!is_api_target("/apix"));
        assert!(!is_api_target("/"));
    }
}
