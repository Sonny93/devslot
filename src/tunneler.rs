//! The hint that opens an instance from the user's computer through Tunneler:
//! a command and a `tunneler://` link, printed text only. devslot never calls
//! Tunneler. The bounds on both segments are shared with Tunneler.

use std::fmt::Write as _;

use serde::Serialize;

/// The longest the SSH alias of the server may be.
pub const MAX_HOST_LENGTH: usize = 64;
/// The longest an instance name may be to get a hint.
pub const MAX_INSTANCE_LENGTH: usize = 255;

/// The shortest hash the short link may carry.
pub const MIN_CODE_LENGTH: usize = 4;
/// The longest hash the short link may carry.
pub const MAX_CODE_LENGTH: usize = 16;

const LINK_PREFIX: &str = "tunneler://devslot";
const SHORT_LINK_PREFIX: &str = "tunneler://ds";
const COMMAND_PREFIX: &str = "tunneler devslot";
const SEGMENT_SEPARATORS: [char; 3] = ['.', '_', '-'];
const UNRESERVED_SEPARATORS: &[u8] = b"-._~";

/// What `[tunneler]` in the global configuration says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TunnelerSetting {
    /// No `[tunneler] host`: the integration is off.
    NotSet,
    /// A valid alias.
    Host(TunnelerHost),
    /// The value cannot be used; the rest of the configuration still loads.
    Invalid {
        /// What is wrong with it.
        reason: String,
    },
}

/// The SSH alias of the server, as the user's computer knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunnelerHost(String);

impl TunnelerHost {
    /// Checks `value` against the bounds shared with Tunneler.
    pub fn parse(value: &str) -> Result<Self, String> {
        check_segment(value, MAX_HOST_LENGTH)?;
        Ok(Self(value.to_owned()))
    }

    /// The alias as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The command and the link that open an instance through Tunneler, in the
/// shape `ds info --json` prints under `tunneler`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TunnelerHint {
    /// The command to run on the user's computer.
    pub command: String,
    /// The link that opens the same thing.
    pub url: String,
}

/// The hint for the instance `instance_name`; `None` when the name is outside
/// the bounds shared with Tunneler. The link is the short form
/// `tunneler://ds/<host>/<hash>` when the hash of the name is not the hash of
/// any of `other_names`, the long form otherwise. The command always carries
/// the full name.
pub fn tunneler_hint<'names>(
    host: &TunnelerHost,
    instance_name: &str,
    other_names: impl IntoIterator<Item = &'names str>,
) -> Option<TunnelerHint> {
    check_segment(instance_name, MAX_INSTANCE_LENGTH).ok()?;
    let encoded_host = percent_encode(&host.0);
    let url = match short_code(instance_name) {
        Some(code) if is_code_unique(code, other_names) => {
            format!("{SHORT_LINK_PREFIX}/{encoded_host}/{code}")
        }
        _ => format!(
            "{LINK_PREFIX}/{encoded_host}/{}",
            percent_encode(instance_name)
        ),
    };
    Some(TunnelerHint {
        command: format!("{COMMAND_PREFIX} {} {instance_name}", host.0),
        url,
    })
}

/// The hash of an instance name: its last segment, after the last `-`, when
/// it holds 4 to 16 lowercase hexadecimal digits.
fn short_code(instance_name: &str) -> Option<&str> {
    let (_, code) = instance_name.rsplit_once('-')?;
    let is_bounded = (MIN_CODE_LENGTH..=MAX_CODE_LENGTH).contains(&code.len());
    let is_hexadecimal = code
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    (is_bounded && is_hexadecimal).then_some(code)
}

fn is_code_unique<'names>(code: &str, other_names: impl IntoIterator<Item = &'names str>) -> bool {
    other_names
        .into_iter()
        .all(|name| name.rsplit_once('-').is_none_or(|(_, other)| other != code))
}

fn check_segment(value: &str, maximum: usize) -> Result<(), String> {
    let Some(first) = value.chars().next() else {
        return Err("is empty".to_owned());
    };
    if value.chars().count() > maximum {
        return Err(format!("is longer than {maximum} characters"));
    }
    if !first.is_ascii_alphanumeric() {
        return Err("must start with a letter or a digit".to_owned());
    }
    let is_allowed = |character: char| {
        character.is_ascii_alphanumeric() || SEGMENT_SEPARATORS.contains(&character)
    };
    if !value.chars().all(is_allowed) {
        return Err("may only hold letters, digits, '.', '_' and '-'".to_owned());
    }
    Ok(())
}

fn percent_encode(segment: &str) -> String {
    let mut encoded = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || UNRESERVED_SEPARATORS.contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn host(alias: &str) -> TunnelerHost {
        TunnelerHost::parse(alias).unwrap()
    }

    #[test]
    fn should_accept_an_alias_made_of_letters_digits_and_separators() {
        assert_eq!(
            TunnelerHost::parse("vega-2.lan_x"),
            Ok(host("vega-2.lan_x"))
        );
    }

    #[test]
    fn should_reject_an_alias_outside_the_bounds() {
        let too_long = "a".repeat(MAX_HOST_LENGTH + 1);

        for value in [
            "",
            too_long.as_str(),
            "-vega",
            ".vega",
            "ve ga",
            "ve/ga",
            "me@vega",
        ] {
            assert!(
                TunnelerHost::parse(value).is_err(),
                "{value:?} was accepted"
            );
        }
    }

    #[test]
    fn should_accept_an_alias_of_the_longest_length() {
        assert!(TunnelerHost::parse(&"a".repeat(MAX_HOST_LENGTH)).is_ok());
    }

    #[test]
    fn should_give_the_command_and_the_link_when_the_name_is_plain() {
        let hint = tunneler_hint(&host("vega"), "web-shop-098a", []).unwrap();

        assert_eq!(hint.command, "tunneler devslot vega web-shop-098a");
        assert_eq!(hint.url, "tunneler://ds/vega/098a");
    }

    fn url_of(name: &str, others: &[&str]) -> String {
        tunneler_hint(&host("vega"), name, others.iter().copied())
            .unwrap()
            .url
    }

    #[test]
    fn should_give_the_short_link_when_no_other_instance_shares_the_hash() {
        assert_eq!(
            url_of("web-shop-098a", &["api-1b2c", "web-shop-098a-x", "plain"]),
            "tunneler://ds/vega/098a"
        );
    }

    #[test]
    fn should_give_the_long_link_when_another_instance_shares_the_hash() {
        assert_eq!(
            url_of("web-shop-098a", &["api-098a"]),
            "tunneler://devslot/vega/web-shop-098a"
        );
    }

    #[test]
    fn should_give_the_long_link_when_the_last_segment_is_not_hexadecimal() {
        assert_eq!(url_of("web-shop", &[]), "tunneler://devslot/vega/web-shop");
        assert_eq!(url_of("web-098A", &[]), "tunneler://devslot/vega/web-098A");
        assert_eq!(url_of("web-098g", &[]), "tunneler://devslot/vega/web-098g");
    }

    #[test]
    fn should_give_the_long_link_when_the_hash_is_outside_four_to_sixteen_digits() {
        let longest = format!("web-{}", "a".repeat(MAX_CODE_LENGTH));
        let too_long = format!("web-{}", "a".repeat(MAX_CODE_LENGTH + 1));

        assert_eq!(
            (
                url_of("web-abc", &[]),
                url_of(&longest, &[]),
                url_of(&too_long, &[]),
            ),
            (
                "tunneler://devslot/vega/web-abc".to_owned(),
                format!("tunneler://ds/vega/{}", "a".repeat(MAX_CODE_LENGTH)),
                format!("tunneler://devslot/vega/{too_long}"),
            )
        );
    }

    #[test]
    fn should_give_the_long_link_when_the_name_has_no_dash() {
        assert_eq!(url_of("a098", &[]), "tunneler://devslot/vega/a098");
    }

    #[test]
    fn should_give_no_hint_when_the_name_has_a_character_outside_the_set() {
        assert_eq!(tunneler_hint(&host("vega"), "web shop", []), None);
    }

    #[test]
    fn should_give_no_hint_when_the_name_starts_with_a_dash() {
        assert_eq!(tunneler_hint(&host("vega"), "-web", []), None);
    }

    #[test]
    fn should_give_no_hint_when_the_name_is_too_long() {
        let name = "a".repeat(MAX_INSTANCE_LENGTH + 1);

        assert_eq!(tunneler_hint(&host("vega"), &name, []), None);
    }

    #[test]
    fn should_give_a_hint_when_the_name_has_the_longest_length() {
        let name = "a".repeat(MAX_INSTANCE_LENGTH);

        assert!(tunneler_hint(&host("vega"), &name, []).is_some());
    }

    #[test]
    fn should_encode_a_space_and_a_non_ascii_character_per_utf8_byte() {
        assert_eq!(percent_encode("a b~é.-_"), "a%20b~%C3%A9.-_");
    }
}
