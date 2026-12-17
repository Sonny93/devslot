//! The text of a command as the envelope carries it: the last lines, bounded,
//! with every character that could hide or reorder text shown as an escape.

use std::fmt::Write as _;

use crate::session_records::is_hidden_character;

/// The most lines of output the envelope keeps.
pub const MAX_LINES: usize = 50;
/// The most bytes of output the envelope keeps.
pub const MAX_BYTES: usize = 16 * 1024;

/// The last [`MAX_LINES`] lines of `bytes`, at most [`MAX_BYTES`], as safe text.
pub fn tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.len().saturating_sub(MAX_LINES);
    let joined = lines[first..]
        .iter()
        .map(|line| escape(line))
        .collect::<Vec<_>>()
        .join("\n");
    cut_to_tail(joined, MAX_BYTES)
}

/// `line` with each control, zero-width or bidirectional character replaced
/// by `\u{..}`. A tab stays.
pub fn escape(line: &str) -> String {
    let mut escaped = String::with_capacity(line.len());
    for character in line.chars() {
        if character != '\t' && is_hidden_character(character) {
            let _ = write!(escaped, "\\u{{{:x}}}", u32::from(character));
        } else {
            escaped.push(character);
        }
    }
    escaped
}

fn cut_to_tail(text: String, limit: usize) -> String {
    if text.len() <= limit {
        return text;
    }
    let mut start = text.len() - limit;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_owned()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_keep_the_last_fifty_lines() {
        let text: String = (1..=80).fold(String::new(), |mut text, number| {
            let _ = writeln!(text, "line {number}");
            text
        });

        let kept = tail(text.as_bytes());

        assert_eq!(kept.lines().count(), MAX_LINES);
        assert!(kept.starts_with("line 31"));
        assert!(kept.ends_with("line 80"));
    }

    #[test]
    fn should_keep_the_last_sixteen_kibibytes_on_a_char_boundary() {
        let text = "é".repeat(MAX_BYTES);

        let kept = tail(text.as_bytes());

        assert!(kept.len() <= MAX_BYTES);
        assert!(kept.chars().all(|character| character == 'é'));
    }

    #[test]
    fn should_show_control_and_bidi_characters_as_escapes() {
        let kept = tail("a\u{1b}[31mb\u{202e}c\u{200b}d\re".as_bytes());

        assert_eq!(kept, "a\\u{1b}[31mb\\u{202e}c\\u{200b}d\\u{d}e");
    }

    #[test]
    fn should_replace_bytes_that_are_not_utf8() {
        let kept = tail(b"ok \xff\xfe end");

        assert!(kept.starts_with("ok "));
        assert!(kept.ends_with(" end"));
    }

    #[test]
    fn should_keep_a_tab_and_give_nothing_for_nothing() {
        assert_eq!(tail(b"a\tb"), "a\tb");
        assert_eq!(tail(b""), "");
    }
}
