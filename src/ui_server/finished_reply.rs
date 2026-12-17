//! The envelope of a command that ran to its end.

use serde_json::{Value, json};

use super::output::{escape, tail};
use super::reply::{Envelope, Reply, status_of_exit};

const MAX_LOG_LINES: usize = 200;
const MAX_LOG_LINE_CHARACTERS: usize = 4096;

/// What a route returns in `result` and what goes in `output`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// No result; `output` is the tail of stdout then stderr.
    Text,
    /// The JSON object the command prints on stdout; `output` is the tail of stderr.
    Json,
    /// The lines of stdout, as `{"lines": [...]}`; `output` is the tail of stderr.
    Lines,
}

/// The answer for a command that ended with `exit_code`.
pub fn finished_reply(exit_code: Option<i32>, stdout: &[u8], stderr: &[u8], shape: Shape) -> Reply {
    let (status, error) = status_of_exit(exit_code);
    let result = result_of(stdout, shape, error.is_none());
    if shape == Shape::Json && error.is_none() && result.is_none() {
        return Reply::api(
            500,
            &Envelope {
                ok: false,
                error: Some("failed"),
                exit_code,
                output: tail(stderr),
                result: None,
            },
        );
    }
    let output = match shape {
        Shape::Text => tail(&[stdout, stderr].concat()),
        Shape::Json | Shape::Lines => tail(stderr),
    };
    Reply::api(
        status,
        &Envelope {
            ok: error.is_none(),
            error,
            exit_code,
            output,
            result,
        },
    )
}

/// The JSON object a command printed, parsed: never copied byte for byte.
pub fn parse_object(stdout: &[u8]) -> Option<Value> {
    serde_json::from_slice::<Value>(stdout)
        .ok()
        .filter(Value::is_object)
}

fn result_of(stdout: &[u8], shape: Shape, is_success: bool) -> Option<Value> {
    match shape {
        Shape::Text => None,
        Shape::Json => parse_object(stdout),
        Shape::Lines => is_success.then(|| json!({ "lines": log_lines(stdout) })),
    }
}

fn log_lines(stdout: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(stdout);
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.len().saturating_sub(MAX_LOG_LINES);
    lines[first..]
        .iter()
        .map(|line| {
            escape(
                &line
                    .chars()
                    .take(MAX_LOG_LINE_CHARACTERS)
                    .collect::<String>(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn body(reply: &Reply) -> Value {
        serde_json::from_slice(reply.body()).unwrap()
    }

    #[test]
    fn should_carry_the_json_of_a_removal_on_a_refusal_too() {
        let reply = finished_reply(
            Some(1),
            br#"{"removable":false}"#,
            b"refused\n",
            Shape::Json,
        );

        assert_eq!(reply.status(), 409);
        let envelope = body(&reply);
        assert_eq!(envelope["error"], "refused");
        assert_eq!(envelope["result"], json!({"removable": false}));
        assert_eq!(envelope["output"], "refused");
    }

    #[test]
    fn should_fail_when_a_command_that_succeeded_printed_no_json() {
        let reply = finished_reply(Some(0), b"not json", b"", Shape::Json);

        assert_eq!(reply.status(), 500);
        assert_eq!(body(&reply)["error"], "failed");
    }

    #[test]
    fn should_return_the_last_log_lines_as_text_never_as_markup() {
        let reply = finished_reply(Some(0), b"<b>one</b>\n\x1b[0mtwo\n", b"", Shape::Lines);

        let envelope = body(&reply);
        assert_eq!(envelope["ok"], true);
        assert_eq!(
            envelope["result"]["lines"],
            json!(["<b>one</b>", "\\u{1b}[0mtwo"])
        );
    }

    #[test]
    fn should_join_stdout_and_stderr_for_a_text_command() {
        let reply = finished_reply(Some(6), b"starting\n", b"app failed\n", Shape::Text);

        let envelope = body(&reply);
        assert_eq!(reply.status(), 502);
        assert_eq!(envelope["error"], "app_failed");
        assert_eq!(envelope["output"], "starting\napp failed");
        assert_eq!(envelope["exit_code"], 6);
        assert_eq!(envelope["result"], Value::Null);
    }

    #[test]
    fn should_refuse_a_json_value_that_is_not_an_object() {
        assert_eq!(parse_object(b"[1]"), None);
        assert_eq!(parse_object(b"\"x\""), None);
        assert_eq!(parse_object(br#"{"a":1}"#), Some(json!({"a": 1})));
    }
}
