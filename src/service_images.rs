//! The image of each compose service, as the registry stores it, and the
//! table of image families known to serve a web page.

use crate::compose::model::ComposeConfig;
use crate::docker::PROBE_PROJECT;
use crate::registry::record::RegisteredService;
use crate::session_records::is_hidden_character;

/// The longest image the registry keeps; a longer one reads as unknown.
pub const MAX_IMAGE_CHARACTERS: usize = 255;

/// The container port that serves a web page, by image family. Shared with
/// the shared services: one table for both.
const WEB_FAMILIES: [(&str, u16); 1] = [("mailpit", 8025)];

/// The family of `image`: the last segment of its repository, without tag or
/// digest (`axllent/mailpit:v1.28` gives `mailpit`).
pub fn family_of(image: &str) -> Option<&str> {
    let without_digest = image.split('@').next()?;
    let name = without_digest.rsplit('/').next()?;
    let family = name.split(':').next()?;
    (!family.is_empty()).then_some(family)
}

/// The container port that serves a web page when `image` is of a known
/// family.
pub fn web_port_of_image(image: &str) -> Option<u16> {
    let family = family_of(image)?;
    WEB_FAMILIES
        .iter()
        .find(|(known, _)| *known == family)
        .map(|(_, port)| *port)
}

/// Whether `image` can be stored and printed: not empty, at most
/// [`MAX_IMAGE_CHARACTERS`] characters, no control or hidden character.
pub fn is_storable_image(image: &str) -> bool {
    !image.is_empty()
        && image.chars().count() <= MAX_IMAGE_CHARACTERS
        && !image
            .chars()
            .any(|character| character.is_control() || is_hidden_character(character))
}

/// The services of a probed compose configuration, by name.
pub fn services_of(config: &ComposeConfig) -> Vec<RegisteredService> {
    config
        .services
        .iter()
        .map(|(name, service)| {
            let is_built = service.build.is_some();
            let default_built_image = format!("{PROBE_PROJECT}-{name}");
            let image = service
                .image
                .as_deref()
                .filter(|image| !(is_built && *image == default_built_image))
                .filter(|image| is_storable_image(image))
                .map(str::to_owned);
            RegisteredService {
                name: name.clone(),
                image,
                is_built,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_take_the_last_segment_of_the_repository_as_the_family() {
        assert_eq!(family_of("axllent/mailpit:v1.28"), Some("mailpit"));
        assert_eq!(family_of("localhost:5000/team/mailpit"), Some("mailpit"));
        assert_eq!(family_of("mailpit@sha256:abcd"), Some("mailpit"));
        assert_eq!(family_of("postgres:18"), Some("postgres"));
    }

    #[test]
    fn should_give_mailpit_its_web_port_and_postgres_none() {
        assert_eq!(web_port_of_image("axllent/mailpit:v1.28"), Some(8025));
        assert_eq!(web_port_of_image("postgres:18"), None);
    }

    #[test]
    fn should_refuse_an_image_that_is_too_long_or_holds_a_control_character() {
        assert!(is_storable_image(&"a".repeat(MAX_IMAGE_CHARACTERS)));
        assert!(!is_storable_image(&"a".repeat(MAX_IMAGE_CHARACTERS + 1)));
        assert!(!is_storable_image("pg\u{1b}[2J"));
        assert!(!is_storable_image(""));
    }

    #[test]
    fn should_leave_the_image_unknown_for_a_service_that_only_builds() {
        let config = ComposeConfig::from_json(
            r#"{"services":{
                "web":{"build":{"context":"."},"image":"devslot-probe-web"},
                "db":{"image":"postgres:18"},
                "api":{"build":".","image":"registry/api:1"}}}"#,
        )
        .unwrap();

        let services = services_of(&config);

        assert_eq!(
            services
                .iter()
                .map(|service| (
                    service.name.as_str(),
                    service.image.as_deref(),
                    service.is_built
                ))
                .collect::<Vec<_>>(),
            [
                ("api", Some("registry/api:1"), true),
                ("db", Some("postgres:18"), false),
                ("web", None, true)
            ]
        );
    }
}
