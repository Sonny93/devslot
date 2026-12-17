//! Reading one HTTP request from a connection: bounded in size and in time,
//! parsed by `httparse`, and never with a body.

use std::io::{self, Read};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// The most bytes a request may take, request line and headers included.
pub const MAX_REQUEST_BYTES: usize = 8 * 1024;
/// The longest a client may take to send its request.
pub const READ_DEADLINE: Duration = Duration::from_secs(10);

const MAX_HEADERS: usize = 32;
const SINGLE_HEADERS: [&str; 5] = [
    "host",
    "origin",
    "sec-fetch-site",
    "x-devslot-ui",
    "content-length",
];

/// One parsed request. The body is never read: a request that announces one is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The method as sent.
    pub method: String,
    /// The request target as sent: path and query string, not decoded.
    pub target: String,
    headers: Vec<(String, String)>,
}

impl Request {
    /// The value of the header `name` (lowercase), `None` when absent.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(header, _)| header == name)
            .map(|(_, value)| value.as_str())
    }
}

/// Why a request was not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadFailure {
    /// Longer than [`MAX_REQUEST_BYTES`], or announcing a body: 413.
    TooLarge,
    /// Not an HTTP request devslot understands: 400.
    Malformed,
    /// The client left or was too slow: nothing is answered.
    Gone,
}

/// What the bytes read so far make.
#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    /// The request is not complete yet.
    Partial,
    /// A whole request.
    Complete(Request),
    /// A request to refuse.
    Failure(ReadFailure),
}

/// Reads one request from `stream`, within [`READ_DEADLINE`] and
/// [`MAX_REQUEST_BYTES`].
pub fn read_request(stream: &mut TcpStream) -> Result<Request, ReadFailure> {
    let deadline = Instant::now() + READ_DEADLINE;
    let mut buffer = Vec::with_capacity(MAX_REQUEST_BYTES);
    let mut chunk = [0_u8; 1024];
    loop {
        match parse(&buffer) {
            Parsed::Complete(request) => return Ok(request),
            Parsed::Failure(failure) => return Err(failure),
            Parsed::Partial if buffer.len() >= MAX_REQUEST_BYTES => {
                return Err(ReadFailure::TooLarge);
            }
            Parsed::Partial => {}
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(ReadFailure::Gone);
        }
        stream
            .set_read_timeout(Some(remaining))
            .map_err(|_| ReadFailure::Gone)?;
        let wanted = chunk.len().min(MAX_REQUEST_BYTES - buffer.len());
        match stream.read(&mut chunk[..wanted]) {
            Ok(0) => return Err(ReadFailure::Gone),
            Ok(count) => buffer.extend_from_slice(&chunk[..count]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Err(ReadFailure::Gone),
        }
    }
}

/// Parses `buffer` as the start of a request.
pub fn parse(buffer: &[u8]) -> Parsed {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut parsed = httparse::Request::new(&mut headers);
    match parsed.parse(buffer) {
        Ok(httparse::Status::Partial) => Parsed::Partial,
        Ok(httparse::Status::Complete(_)) => from_complete(&parsed),
        Err(_) => Parsed::Failure(ReadFailure::Malformed),
    }
}

fn from_complete(parsed: &httparse::Request<'_, '_>) -> Parsed {
    let (Some(method), Some(target)) = (parsed.method, parsed.path) else {
        return Parsed::Failure(ReadFailure::Malformed);
    };
    let mut headers = Vec::with_capacity(parsed.headers.len());
    for header in parsed.headers.iter() {
        let Ok(value) = std::str::from_utf8(header.value) else {
            return Parsed::Failure(ReadFailure::Malformed);
        };
        headers.push((header.name.to_ascii_lowercase(), value.trim().to_owned()));
    }
    let request = Request {
        method: method.to_owned(),
        target: target.to_owned(),
        headers,
    };
    match check_headers(&request) {
        Some(failure) => Parsed::Failure(failure),
        None => Parsed::Complete(request),
    }
}

fn check_headers(request: &Request) -> Option<ReadFailure> {
    if SINGLE_HEADERS.iter().any(|name| is_repeated(request, name)) {
        return Some(ReadFailure::Malformed);
    }
    let has_body = request
        .header("content-length")
        .is_some_and(|length| length != "0")
        || request.header("transfer-encoding").is_some();
    has_body.then_some(ReadFailure::TooLarge)
}

fn is_repeated(request: &Request, name: &str) -> bool {
    request
        .headers
        .iter()
        .filter(|(header, _)| header == name)
        .count()
        > 1
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use pretty_assertions::assert_eq;

    use super::*;

    fn complete(text: &str) -> Request {
        match parse(text.as_bytes()) {
            Parsed::Complete(request) => request,
            other => panic!("expected a complete request, got {other:?}"),
        }
    }

    #[test]
    fn should_read_the_method_target_and_lowercase_headers_of_a_complete_request() {
        let request =
            complete("GET /api/state HTTP/1.1\r\nHost: localhost:19999\r\nX-Devslot-UI: 1\r\n\r\n");

        assert_eq!(request.method, "GET");
        assert_eq!(request.target, "/api/state");
        assert_eq!(request.header("host"), Some("localhost:19999"));
        assert_eq!(request.header("x-devslot-ui"), Some("1"));
    }

    #[test]
    fn should_wait_for_more_bytes_when_the_headers_are_not_finished() {
        assert_eq!(
            parse(b"GET / HTTP/1.1\r\nHost: localhost\r\n"),
            Parsed::Partial
        );
    }

    #[test]
    fn should_refuse_a_request_that_announces_a_body() {
        let with_length = "POST /api/instances/a/start HTTP/1.1\r\nHost: localhost\r\nContent-Length: 4\r\n\r\nabcd";
        let chunked = "POST /x HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n";

        assert_eq!(
            parse(with_length.as_bytes()),
            Parsed::Failure(ReadFailure::TooLarge)
        );
        assert_eq!(
            parse(chunked.as_bytes()),
            Parsed::Failure(ReadFailure::TooLarge)
        );
    }

    #[test]
    fn should_accept_an_empty_content_length() {
        let request = complete("POST /x HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n\r\n");

        assert_eq!(request.method, "POST");
    }

    #[test]
    fn should_refuse_a_security_header_sent_twice() {
        let text = "GET / HTTP/1.1\r\nHost: localhost\r\nHost: evil.test\r\n\r\n";

        assert_eq!(
            parse(text.as_bytes()),
            Parsed::Failure(ReadFailure::Malformed)
        );
    }

    #[test]
    fn should_refuse_garbage_and_too_many_headers() {
        let mut many = String::from("GET / HTTP/1.1\r\n");
        for index in 0..40 {
            let _ = write!(many, "X-{index}: a\r\n");
        }
        many.push_str("\r\n");

        assert_eq!(
            parse(b"\x00\x01garbage\r\n\r\n"),
            Parsed::Failure(ReadFailure::Malformed)
        );
        assert_eq!(
            parse(many.as_bytes()),
            Parsed::Failure(ReadFailure::Malformed)
        );
    }
}
