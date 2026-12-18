//! What the server sends back: the JSON envelope every API route answers
//! with, the embedded files, and the headers both carry.

use std::io::Write;

use serde::Serialize;
use serde_json::Value;

use super::guard::Rejection;

const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
const JSON_TYPE: &str = "application/json; charset=utf-8";

/// The body of every API answer.
#[derive(Debug, Clone, Serialize)]
pub struct Envelope {
    /// Whether the command succeeded.
    pub ok: bool,
    /// The error code, `null` on success.
    pub error: Option<&'static str>,
    /// The exit code of the command, when one ran to its end.
    pub exit_code: Option<i32>,
    /// The tail of what the command printed.
    pub output: String,
    /// What the route returns, `null` when it returns nothing.
    pub result: Option<Value>,
}

/// One HTTP answer, ready to write.
#[derive(Debug, Clone)]
pub struct Reply {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
    is_api: bool,
}

impl Reply {
    /// An embedded file.
    pub fn file(content_type: &'static str, body: &'static str) -> Self {
        Self {
            status: 200,
            content_type,
            body: body.as_bytes().to_vec(),
            is_api: false,
        }
    }

    /// An API answer.
    pub fn api(status: u16, envelope: &Envelope) -> Self {
        let body = serde_json::to_vec(envelope).unwrap_or_else(|_| FALLBACK_BODY.to_vec());
        Self {
            status,
            content_type: JSON_TYPE,
            body,
            is_api: true,
        }
    }

    /// An API answer that only names an error.
    pub fn error(status: u16, error: &'static str) -> Self {
        Self::api(
            status,
            &Envelope {
                ok: false,
                error: Some(error),
                exit_code: None,
                output: String::new(),
                result: None,
            },
        )
    }

    /// The answer to a refused request.
    pub fn rejection(rejection: Rejection) -> Self {
        Self::error(rejection.status, rejection.error)
    }

    /// The HTTP status.
    pub const fn status(&self) -> u16 {
        self.status
    }

    /// The body.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// Writes the answer, then ends the connection.
    pub fn write_to(&self, stream: &mut impl Write) -> std::io::Result<()> {
        let cache = if self.is_api {
            "Cache-Control: no-store\r\n"
        } else {
            ""
        };
        let head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nContent-Security-Policy: {CONTENT_SECURITY_POLICY}\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n{cache}Connection: close\r\n\r\n",
            self.status,
            reason(self.status),
            self.content_type,
            self.body.len(),
        );
        stream.write_all(head.as_bytes())?;
        stream.write_all(&self.body)?;
        stream.flush()
    }
}

const FALLBACK_BODY: &[u8] =
    br#"{"ok":false,"error":"failed","exit_code":null,"output":"","result":null}"#;

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Content Too Large",
        429 => "Too Many Requests",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    }
}

/// How a `ds` exit code shows in the answer: the HTTP status and the error
/// code, `None` for a success.
pub fn status_of_exit(exit_code: Option<i32>) -> (u16, Option<&'static str>) {
    match exit_code {
        Some(0) => (200, None),
        Some(1) => (409, Some("refused")),
        Some(4) => (404, Some("unknown_instance")),
        Some(5) => (409, Some("port_busy")),
        Some(6) => (502, Some("app_failed")),
        Some(7) => (503, Some("no_systemd")),
        _ => (500, Some("failed")),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn written(reply: &Reply) -> String {
        let mut bytes = Vec::new();
        reply.write_to(&mut bytes).unwrap();
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn should_map_each_ds_exit_code_to_its_status_and_error() {
        let table = [
            (Some(0), 200, None),
            (Some(1), 409, Some("refused")),
            (Some(2), 500, Some("failed")),
            (Some(3), 500, Some("failed")),
            (Some(4), 404, Some("unknown_instance")),
            (Some(5), 409, Some("port_busy")),
            (Some(6), 502, Some("app_failed")),
            (Some(7), 503, Some("no_systemd")),
            (Some(126), 500, Some("failed")),
            (Some(127), 500, Some("failed")),
            (None, 500, Some("failed")),
        ];

        for (exit_code, status, error) in table {
            assert_eq!(status_of_exit(exit_code), (status, error), "{exit_code:?}");
        }
    }

    #[test]
    fn should_send_the_security_headers_and_no_cors_header_with_an_api_answer() {
        let text = written(&Reply::error(403, "forbidden_host"));

        assert!(text.starts_with("HTTP/1.1 403 Forbidden\r\n"));
        assert!(text.contains("Cache-Control: no-store\r\n"));
        assert!(text.contains("X-Content-Type-Options: nosniff\r\n"));
        assert!(text.contains("Referrer-Policy: no-referrer\r\n"));
        assert!(text.contains(
            "Content-Security-Policy: default-src 'self'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\n"
        ));
        assert!(!text.to_ascii_lowercase().contains("access-control-"));
        assert!(
            text.ends_with(
                r#""error":"forbidden_host","exit_code":null,"output":"","result":null}"#
            )
        );
    }

    #[test]
    fn should_not_forbid_caching_an_embedded_file() {
        let text = written(&Reply::file("text/css; charset=utf-8", "a{}"));

        assert!(!text.contains("Cache-Control"));
        assert!(text.contains("Content-Length: 3\r\n"));
        assert!(text.ends_with("\r\n\r\na{}"));
    }
}
