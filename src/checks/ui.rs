//! The check on `[ui] port` in the global configuration.

use std::path::Path;

use super::finding::{Check, Finding, Level};
use crate::global_config::SlotGeometry;
use crate::ui_setting::UiSetting;

const PORT_KEY: &str = "ui.port";

/// Reports a `[ui] port` that cannot be used, and a port the slots may hand
/// to an instance. The rest of devslot keeps working either way.
pub fn check_ui(
    setting: &UiSetting,
    geometry: SlotGeometry,
    config_file: &Path,
) -> Option<Finding> {
    if let UiSetting::Invalid { reason } = setting {
        return Some(
            Finding::new(
                Level::Error,
                Check::UiPortInvalid,
                format!(
                    "invalid [ui] port in {}: {reason}; the web interface uses the default port until it is fixed",
                    config_file.display()
                ),
            )
            .for_key(PORT_KEY),
        );
    }
    let port = setting.port();
    geometry.contains_port(port).then(|| {
        Finding::new(
            Level::Error,
            Check::UiPortInSlotRange,
            format!(
                "[ui] port {port} lies inside the port range of the slots: an instance may be given it; pick a port outside the range"
            ),
        )
        .for_key(PORT_KEY)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry() -> SlotGeometry {
        SlotGeometry::default()
    }

    #[test]
    fn should_report_an_error_naming_the_key_when_the_port_is_invalid() {
        let setting = UiSetting::Invalid {
            reason: "must be an integer".to_owned(),
        };

        let finding = check_ui(&setting, geometry(), Path::new("/c/config.toml")).unwrap();

        assert_eq!(finding.check, Check::UiPortInvalid);
        assert_eq!(finding.key.as_deref(), Some("ui.port"));
        assert!(
            finding
                .message
                .starts_with("invalid [ui] port in /c/config.toml: must be an integer")
        );
    }

    #[test]
    fn should_report_an_error_when_the_port_lies_inside_the_slot_range() {
        let finding = check_ui(&UiSetting::Port(20500), geometry(), Path::new("/c")).unwrap();

        assert_eq!(finding.check, Check::UiPortInSlotRange);
    }

    #[test]
    fn should_report_nothing_for_the_default_port_or_one_outside_the_range() {
        assert_eq!(
            check_ui(&UiSetting::NotSet, geometry(), Path::new("/c")),
            None
        );
        assert_eq!(
            check_ui(&UiSetting::Port(31000), geometry(), Path::new("/c")),
            None
        );
    }
}
