use super::keep_open_duration::parse_keep_open_seconds;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClientPuppetKeepOpen {
    Countdown { seconds: u64 },
    Forever,
}

impl ClientPuppetKeepOpen {
    pub const DEFAULT_COUNTDOWN_SECONDS: u64 = 25;

    /// Convert the optional-value CLI flag into client-puppet keep-open behavior.
    ///
    /// # Errors
    ///
    /// Returns an error if the supplied duration cannot be parsed, is zero, or cannot be
    /// represented by the client runtime seconds property.
    pub fn from_cli(value: Option<Option<String>>) -> eyre::Result<Self> {
        match value {
            None => Ok(Self::default()),
            Some(None) => Ok(Self::Forever),
            Some(Some(raw)) => Ok(Self::Countdown {
                seconds: parse_keep_open_seconds(&raw)?,
            }),
        }
    }

    #[must_use]
    pub fn property_seconds(self) -> String {
        match self {
            Self::Countdown { seconds } => seconds.to_string(),
            Self::Forever => "-1".to_string(),
        }
    }

    #[must_use]
    pub const fn countdown_seconds(self) -> Option<u64> {
        match self {
            Self::Countdown { seconds } => Some(seconds),
            Self::Forever => None,
        }
    }
}

impl Default for ClientPuppetKeepOpen {
    fn default() -> Self {
        Self::Countdown {
            seconds: Self::DEFAULT_COUNTDOWN_SECONDS,
        }
    }
}
