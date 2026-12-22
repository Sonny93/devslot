//! Which checkouts are devslot projects, and which registered ones a hook
//! leaves to `ds up`. Every automatic registration asks here.

use crate::compose::selection::DevComposeSelection;
use crate::project_config::ProjectConfig;
use crate::registry::record::InstanceRecord;

/// Whether the checkout is a devslot project: it has a dev compose file, or
/// its configuration declares an app or ports (`run`, `[ports] extra`,
/// `[web] port`). A `[compose] file` that does not exist is an error, never a
/// project without compose.
pub fn is_devslot_project(config: &ProjectConfig, selection: &DevComposeSelection) -> bool {
    match selection {
        DevComposeSelection::Selected(_) => true,
        DevComposeSelection::ConfiguredMissing(_) => false,
        DevComposeSelection::NoneFound => {
            config.run.is_some()
                || !config.extra_ports.names.is_empty()
                || config.web_port.is_some()
        }
    }
}

/// Whether the dev compose of a registered checkout went away (a branch
/// switch) while its entry still lists services or a shared database: only an
/// explicit `ds up` may drop them.
pub fn has_lost_compose(instance: &InstanceRecord, selection: &DevComposeSelection) -> bool {
    let has_services = instance
        .services
        .as_ref()
        .is_some_and(|services| !services.is_empty());
    let has_shared_database = instance
        .shared
        .iter()
        .any(|shared| shared.assignment.is_some());
    !matches!(selection, DevComposeSelection::Selected(_)) && (has_services || has_shared_database)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_project(devslot_toml: &str, selection: &DevComposeSelection) -> bool {
        is_devslot_project(&ProjectConfig::from_text(devslot_toml).unwrap(), selection)
    }

    #[test]
    fn should_accept_a_checkout_without_compose_when_it_declares_an_app_or_a_port() {
        for text in [
            "run = \"serve\"",
            "[ports]\nextra = [\"DOCS_PORT\"]",
            "[web]\nport = \"DOCS_PORT\"",
        ] {
            assert!(is_project(text, &DevComposeSelection::NoneFound), "{text}");
        }
    }

    #[test]
    fn should_reject_a_checkout_without_compose_when_it_declares_neither_app_nor_port() {
        for text in ["", "[land]\npush = false", "[ports]\nextra = []"] {
            assert!(!is_project(text, &DevComposeSelection::NoneFound), "{text}");
        }
    }

    #[test]
    fn should_reject_a_checkout_when_the_configured_compose_file_is_missing() {
        let missing = DevComposeSelection::ConfiguredMissing("custom.yml".to_owned());

        assert!(!is_project("run = \"serve\"", &missing));
    }
}
