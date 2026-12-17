//! The text of a command as the envelope carries it: the last lines, bounded,
//! with every character that could hide or reorder text shown as an escape.

use std::fmt::Write as _;

use crate::session_records::is_hidden_character;

/// The most lines of output the envelope keeps.
pub const MAX_LINES: usize = 50;
/// The most bytes of output the envelope keeps.
pub const MAX_BYTES: usize = 16 * 1024;
/// The most lines of a journal the logs route keeps.
pub const MAX_LOG_LINES: usize = 200;
/// The most characters of one journal line, the cut mark included.
pub const MAX_LOG_LINE_CHARACTERS: usize = 2000;
/// The most bytes of a journal the logs route keeps.
pub const MAX_LOG_BYTES: usize = 256 * 1024;

const ESCAPE: char = '\u{1b}';
const BELL: char = '\u{7}';
const CUT_MARK: char = '…';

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
        if character != '\t' && (is_hidden_character(character) || is_invisible(character)) {
            let _ = write!(escaped, "\\u{{{:x}}}", u32::from(character));
        } else {
            escaped.push(character);
        }
    }
    escaped
}

/// The last [`MAX_LOG_LINES`] lines of a journal, at most [`MAX_LOG_BYTES`]:
/// terminal escape sequences removed, every other hidden character shown as an
/// escape, each line cut to [`MAX_LOG_LINE_CHARACTERS`].
pub fn log_lines(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.len().saturating_sub(MAX_LOG_LINES);
    let cleaned: Vec<String> = lines[first..]
        .iter()
        .map(|line| cut_line(&escape(&strip_terminal_sequences(line))))
        .collect();
    keep_last_bytes(cleaned, MAX_LOG_BYTES)
}

fn keep_last_bytes(lines: Vec<String>, limit: usize) -> Vec<String> {
    let mut total = 0;
    let mut kept = lines
        .into_iter()
        .rev()
        .take_while(|line| {
            total += line.len() + 1;
            total <= limit
        })
        .collect::<Vec<_>>();
    kept.reverse();
    kept
}

/// Characters that render as nothing and that `is_hidden_character` does not
/// list: the Unicode tag block, the Arabic letter mark, the soft hyphen, the
/// combining grapheme joiner, the Mongolian vowel separator and the Hangul fillers.
fn is_invisible(character: char) -> bool {
    matches!(
        character,
        '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{180e}'
            | '\u{3164}'
            | '\u{ffa0}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

fn cut_line(line: &str) -> String {
    if line.chars().count() <= MAX_LOG_LINE_CHARACTERS {
        return line.to_owned();
    }
    let mut cut: String = line.chars().take(MAX_LOG_LINE_CHARACTERS - 1).collect();
    cut.push(CUT_MARK);
    cut
}

/// `line` without the CSI (`ESC [ ... final`), OSC (`ESC ] ... BEL` or `ESC \`)
/// and two-character escape sequences that are complete. An `ESC` that starts
/// no complete sequence stays, and `escape` then shows it: the text after it is
/// never swallowed.
fn strip_terminal_sequences(line: &str) -> String {
    let characters: Vec<char> = line.chars().collect();
    let mut stripped = String::with_capacity(line.len());
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        if character == ESCAPE
            && let Some(end) = sequence_end(&characters, index)
        {
            index = end;
            continue;
        }
        stripped.push(character);
        index += 1;
    }
    stripped
}

/// The index after the complete sequence that starts with the `ESC` at `start`.
fn sequence_end(characters: &[char], start: usize) -> Option<usize> {
    match characters.get(start + 1)? {
        '[' => control_sequence_end(characters, start + 2),
        ']' => string_sequence_end(characters, start + 2),
        '\u{20}'..='\u{7e}' => Some(start + 2),
        _ => None,
    }
}

fn control_sequence_end(characters: &[char], from: usize) -> Option<usize> {
    for (offset, character) in characters[from..].iter().enumerate() {
        match character {
            '\u{20}'..='\u{3f}' => {}
            '\u{40}'..='\u{7e}' => return Some(from + offset + 1),
            _ => return None,
        }
    }
    None
}

fn string_sequence_end(characters: &[char], from: usize) -> Option<usize> {
    for (offset, character) in characters[from..].iter().enumerate() {
        let position = from + offset;
        if *character == BELL {
            return Some(position + 1);
        }
        if *character == ESCAPE && characters.get(position + 1) == Some(&'\\') {
            return Some(position + 2);
        }
    }
    None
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

    fn numbered_lines(count: usize) -> String {
        (1..=count).fold(String::new(), |mut text, number| {
            let _ = writeln!(text, "line {number}");
            text
        })
    }

    #[test]
    fn should_keep_the_last_two_hundred_lines_of_a_journal() {
        let lines = log_lines(numbered_lines(250).as_bytes());

        assert_eq!(lines.len(), MAX_LOG_LINES);
        assert_eq!(lines.first().map(String::as_str), Some("line 51"));
        assert_eq!(lines.last().map(String::as_str), Some("line 250"));
    }

    #[test]
    fn should_remove_color_and_title_sequences_from_a_journal_line() {
        let lines = log_lines(
            b"\x1b[1;31mred\x1b[0m ok\n\x1b]0;title\x07after\n\x1b]8;;http://x\x1b\\link\n",
        );

        assert_eq!(lines, vec!["red ok", "after", "link"]);
    }

    #[test]
    fn should_show_bidi_and_bell_characters_of_a_journal_as_escapes() {
        let lines = log_lines("a\u{202e}b\u{7}c".as_bytes());

        assert_eq!(lines, vec!["a\\u{202e}b\\u{7}c"]);
    }

    #[test]
    fn should_show_invisible_characters_of_a_journal_as_escapes() {
        let lines = log_lines("a\u{e0041}\u{61c}\u{ad}b".as_bytes());

        assert_eq!(lines, vec!["a\\u{e0041}\\u{61c}\\u{ad}b"]);
    }

    #[test]
    fn should_keep_the_text_after_a_sequence_that_never_ends() {
        let lines = log_lines("a\x1b]b status=403\n\x1b[12é status=1\nz\x1b".as_bytes());

        assert_eq!(
            lines,
            vec!["a\\u{1b}]b status=403", "\\u{1b}[12é status=1", "z\\u{1b}"]
        );
    }

    #[test]
    fn should_cut_a_journal_line_of_five_thousand_characters() {
        let lines = log_lines("x".repeat(5000).as_bytes());

        assert_eq!(lines[0].chars().count(), MAX_LOG_LINE_CHARACTERS);
        assert!(lines[0].ends_with('…'));
    }

    #[test]
    fn should_keep_a_journal_line_of_exactly_the_limit_whole() {
        let lines = log_lines("x".repeat(MAX_LOG_LINE_CHARACTERS).as_bytes());

        assert_eq!(lines[0].chars().count(), MAX_LOG_LINE_CHARACTERS);
        assert!(!lines[0].ends_with('…'));
    }

    #[test]
    fn should_keep_the_newest_lines_when_a_journal_exceeds_the_byte_limit() {
        let text = format!("old\n{}", "é".repeat(1000) + "\n").repeat(200);

        let lines = log_lines(text.as_bytes());

        assert!(lines.iter().map(|line| line.len() + 1).sum::<usize>() <= MAX_LOG_BYTES);
        assert_eq!(
            lines.last().map(String::as_str),
            Some("é".repeat(1000).as_str())
        );
    }

    #[test]
    fn should_keep_a_tab_and_give_nothing_for_nothing() {
        assert_eq!(tail(b"a\tb"), "a\tb");
        assert_eq!(tail(b""), "");
    }
}
