//! The `[ui]` table of the global configuration: the port of the web
//! interface.

/// The port of the web interface when `[ui] port` is not set.
pub const DEFAULT_UI_PORT: u16 = 19999;

/// The lowest port `[ui] port` may name: the ones below need privileges.
pub const LOWEST_UI_PORT: i64 = 1024;

/// The highest port `[ui] port` may name.
pub const HIGHEST_UI_PORT: i64 = 65535;

/// What `[ui]` in the global configuration says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiSetting {
    /// No `[ui] port`: the default port is used.
    NotSet,
    /// A valid port.
    Port(u16),
    /// A value that cannot be used; the default port stays in force.
    Invalid {
        /// What is wrong with it.
        reason: String,
    },
}

impl UiSetting {
    /// The port the web interface listens on: the configured one, else the default.
    pub const fn port(&self) -> u16 {
        match self {
            Self::Port(port) => *port,
            Self::NotSet | Self::Invalid { .. } => DEFAULT_UI_PORT,
        }
    }

    /// Reads a port from its TOML integer.
    pub fn from_integer(value: i64) -> Self {
        if !(LOWEST_UI_PORT..=HIGHEST_UI_PORT).contains(&value) {
            return Self::Invalid {
                reason: format!(
                    "{value} is not a port between {LOWEST_UI_PORT} and {HIGHEST_UI_PORT}"
                ),
            };
        }
        u16::try_from(value).map_or_else(
            |_| Self::Invalid {
                reason: format!("{value} is not a port"),
            },
            Self::Port,
        )
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_use_the_default_port_when_nothing_is_set_or_the_value_is_invalid() {
        let invalid = UiSetting::Invalid {
            reason: "x".to_owned(),
        };

        assert_eq!(UiSetting::NotSet.port(), DEFAULT_UI_PORT);
        assert_eq!(invalid.port(), DEFAULT_UI_PORT);
    }

    #[test]
    fn should_accept_a_port_inside_the_unprivileged_range() {
        assert_eq!(UiSetting::from_integer(29999), UiSetting::Port(29999));
        assert_eq!(UiSetting::from_integer(1024), UiSetting::Port(1024));
    }

    #[test]
    fn should_refuse_a_port_outside_the_unprivileged_range() {
        assert!(matches!(
            UiSetting::from_integer(80),
            UiSetting::Invalid { .. }
        ));
        assert!(matches!(
            UiSetting::from_integer(70000),
            UiSetting::Invalid { .. }
        ));
    }
}
