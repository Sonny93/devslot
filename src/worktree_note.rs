//! What a worktree is for: a one-line description and the link of its ticket,
//! written by `ds describe` and shown by `ds ls` and `ds ui`. devslot stores
//! and prints them as given and never opens the link, so both are checked
//! once, here, when they are written and again when they are read back.

use thiserror::Error;
use url::{Host, Url};

use crate::session_records::is_hidden_character;

/// The most characters of a description.
pub const MAX_DESCRIPTION_CHARACTERS: usize = 200;
/// The most characters of a ticket link, as given and as stored.
pub const MAX_TICKET_CHARACTERS: usize = 2048;

const REQUIRED_SCHEME: &str = "https";

/// The description and the ticket of a worktree; both optional.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorktreeNote {
    /// What the worktree does, on one line.
    pub description: Option<String>,
    /// The ticket of the work.
    pub ticket: Option<TicketLink>,
}

/// A ticket link the WHATWG URL parser accepted, as it serializes it, with the
/// domain it shows. Only built by [`parse_ticket`], so the link served and the
/// domain displayed come from the same parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketLink {
    url: String,
    host: String,
}

impl TicketLink {
    /// The `https://` link, normalized.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The domain of the link, in punycode when it is not ASCII.
    pub fn host(&self) -> &str {
        &self.host
    }
}

/// Why a description or a ticket link is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum NoteError {
    /// Nothing but blanks.
    #[error("the description is empty")]
    EmptyDescription,
    /// Longer than [`MAX_DESCRIPTION_CHARACTERS`].
    #[error("the description is longer than 200 characters")]
    DescriptionTooLong,
    /// A line break, a control character or a bidirectional or zero-width one.
    #[error("the description must be one line without control or bidirectional characters")]
    HiddenCharacterInDescription,
    /// Longer than [`MAX_TICKET_CHARACTERS`].
    #[error("the ticket link is longer than 2048 characters")]
    TicketTooLong,
    /// A blank, a control character, a bidirectional or zero-width one, or a
    /// backslash, which URL parsers read as a slash.
    #[error(
        "the ticket link must not hold blanks, control or bidirectional characters or backslashes"
    )]
    HiddenCharacterInTicket,
    /// Not a URL the parser accepts.
    #[error("the ticket link is not a valid URL")]
    TicketNotAUrl,
    /// A scheme other than `https`.
    #[error("the ticket link must start with https://")]
    TicketNotHttps,
    /// `user@` or `user:password@` before the host.
    #[error("the ticket link must not hold credentials (user@): the domain shown would be wrong")]
    TicketHasCredentials,
    /// No host, or an IP address instead of a domain.
    #[error("the ticket link must have a domain name as its host")]
    TicketHostNotADomain,
}

/// The hidden characters of the sessions, plus the invisible format and
/// separator characters they let through: soft hyphen, Arabic letter mark,
/// Mongolian vowel separator, line and paragraph separators, tag characters.
fn is_invisible_character(character: char) -> bool {
    is_hidden_character(character)
        || matches!(
            character,
            '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{2028}' | '\u{2029}' | '\u{E0000}'
                ..='\u{E007F}'
        )
}

/// Checks a description: one line of at most 200 characters, trimmed. Hidden
/// characters are refused, not removed, so the text stored is the text meant.
pub fn parse_description(text: &str) -> Result<String, NoteError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(NoteError::EmptyDescription);
    }
    if trimmed.chars().any(is_invisible_character) {
        return Err(NoteError::HiddenCharacterInDescription);
    }
    if trimmed.chars().count() > MAX_DESCRIPTION_CHARACTERS {
        return Err(NoteError::DescriptionTooLong);
    }
    Ok(trimmed.to_owned())
}

/// Checks a ticket link: `https://`, a domain name as host, no credentials, at
/// most 2048 characters. The link kept and the domain shown both come from the
/// WHATWG parse, so a Unicode domain is stored and shown in punycode.
pub fn parse_ticket(text: &str) -> Result<TicketLink, NoteError> {
    if text.chars().count() > MAX_TICKET_CHARACTERS {
        return Err(NoteError::TicketTooLong);
    }
    if text.chars().any(|character| {
        is_invisible_character(character) || character.is_whitespace() || character == '\\'
    }) {
        return Err(NoteError::HiddenCharacterInTicket);
    }
    let parsed = Url::parse(text).map_err(|_| NoteError::TicketNotAUrl)?;
    if parsed.scheme() != REQUIRED_SCHEME {
        return Err(NoteError::TicketNotHttps);
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(NoteError::TicketHasCredentials);
    }
    let Some(Host::Domain(domain)) = parsed.host() else {
        return Err(NoteError::TicketHostNotADomain);
    };
    if parsed.as_str().len() > MAX_TICKET_CHARACTERS {
        return Err(NoteError::TicketTooLong);
    }
    Ok(TicketLink {
        host: domain.to_owned(),
        url: parsed.as_str().to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_trim_and_keep_a_one_line_description() {
        assert_eq!(
            parse_description("  Fix the login redirect  ").as_deref(),
            Ok("Fix the login redirect")
        );
    }

    #[test]
    fn should_refuse_a_description_with_a_line_break_or_a_bidirectional_character() {
        for text in [
            "one\ntwo",
            "tab\there",
            "evil\u{202E}txt",
            "zero\u{200B}width",
        ] {
            assert_eq!(
                parse_description(text),
                Err(NoteError::HiddenCharacterInDescription),
                "{text:?}"
            );
        }
    }

    #[test]
    fn should_refuse_an_empty_or_too_long_description() {
        assert_eq!(parse_description("   "), Err(NoteError::EmptyDescription));
        assert_eq!(
            parse_description(&"a".repeat(MAX_DESCRIPTION_CHARACTERS + 1)),
            Err(NoteError::DescriptionTooLong)
        );
        assert!(parse_description(&"a".repeat(MAX_DESCRIPTION_CHARACTERS)).is_ok());
    }

    #[test]
    fn should_accept_a_notion_link_and_give_its_domain() {
        let link =
            parse_ticket("https://app.notion.com/p/432af51c3428813c9358fad5ac4ee5c5").unwrap();

        assert_eq!(link.host(), "app.notion.com");
        assert_eq!(
            link.url(),
            "https://app.notion.com/p/432af51c3428813c9358fad5ac4ee5c5"
        );
    }

    #[test]
    fn should_refuse_a_link_that_is_not_https() {
        for text in [
            "http://app.notion.com/p/1",
            "javascript:alert(1)",
            "ftp://a.example/",
            "notion.so/p/1",
        ] {
            assert!(parse_ticket(text).is_err(), "{text}");
        }
        assert_eq!(
            parse_ticket("http://app.notion.com/p/1"),
            Err(NoteError::TicketNotHttps)
        );
    }

    #[test]
    fn should_refuse_credentials_before_the_host() {
        assert_eq!(
            parse_ticket("https://notion.so@evil.example/"),
            Err(NoteError::TicketHasCredentials)
        );
        assert_eq!(
            parse_ticket("https://user:secret@app.notion.com/"),
            Err(NoteError::TicketHasCredentials)
        );
    }

    #[test]
    fn should_refuse_a_backslash_that_a_parser_reads_as_a_slash() {
        assert_eq!(
            parse_ticket("https://evil.example\\@app.notion.com/"),
            Err(NoteError::HiddenCharacterInTicket)
        );
    }

    #[test]
    fn should_refuse_invisible_format_and_separator_characters_in_a_description() {
        for text in [
            "a\u{E0041}b",
            "a\u{061C}b",
            "a\u{2028}b",
            "a\u{00AD}b",
            "a\u{180E}b",
        ] {
            assert_eq!(
                parse_description(text),
                Err(NoteError::HiddenCharacterInDescription),
                "{text:?}"
            );
        }
    }

    #[test]
    fn should_refuse_blanks_and_hidden_characters_in_a_link() {
        for text in [
            "https://app.notion.com/p/1\n",
            "https://app.notion.com/ p",
            "https://app.notion.com/\u{202E}p",
            "https://app.notion.com/\u{200B}",
        ] {
            assert_eq!(
                parse_ticket(text),
                Err(NoteError::HiddenCharacterInTicket),
                "{text:?}"
            );
        }
    }

    #[test]
    fn should_refuse_an_ip_address_or_a_missing_host() {
        assert_eq!(
            parse_ticket("https://127.0.0.1/p"),
            Err(NoteError::TicketHostNotADomain)
        );
        assert_eq!(
            parse_ticket("https://[::1]/p"),
            Err(NoteError::TicketHostNotADomain)
        );
        assert!(parse_ticket("https://").is_err());
    }

    #[test]
    fn should_show_a_unicode_domain_in_punycode() {
        let link = parse_ticket("https://аррӏе.example/ticket").unwrap();

        assert!(link.host().starts_with("xn--"), "{}", link.host());
        assert!(link.url().starts_with("https://xn--"));
        assert!(link.url().is_ascii());
    }

    #[test]
    fn should_refuse_a_link_longer_than_the_limit() {
        let long = format!(
            "https://app.notion.com/{}",
            "a".repeat(MAX_TICKET_CHARACTERS)
        );

        assert_eq!(parse_ticket(&long), Err(NoteError::TicketTooLong));
    }

    #[test]
    fn should_lowercase_the_domain_the_way_the_parser_does() {
        let link = parse_ticket("https://APP.Notion.COM/p/1").unwrap();

        assert_eq!(link.host(), "app.notion.com");
    }
}
