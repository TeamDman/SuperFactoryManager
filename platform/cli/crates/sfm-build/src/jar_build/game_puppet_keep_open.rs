use super::keep_open_duration::parse_keep_open_seconds;

/// Optional final-world hold for a game-puppet preview.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GamePuppetKeepOpen {
    /// Return to title immediately when the final puppet succeeds.
    #[default]
    None,
    /// Hold the final puppet world for a finite duration before returning to title.
    Countdown { seconds: u64 },
    /// Leave the final puppet world open until the user closes the client.
    Forever,
}

impl GamePuppetKeepOpen {
    /// # Errors
    ///
    /// Returns an error when a supplied keep-open duration is invalid.
    pub fn from_cli(value: Option<Option<String>>) -> eyre::Result<Self> {
        match value {
            None => Ok(Self::None),
            Some(None) => Ok(Self::Forever),
            Some(Some(raw)) => Ok(Self::Countdown {
                seconds: parse_keep_open_seconds(&raw)?,
            }),
        }
    }

    #[must_use]
    pub fn property_seconds(self) -> i32 {
        match self {
            Self::None => 0,
            Self::Countdown { seconds } => i32::try_from(seconds).unwrap_or(i32::MAX),
            Self::Forever => -1,
        }
    }

    #[must_use]
    pub const fn countdown_seconds(self) -> Option<u64> {
        match self {
            Self::Countdown { seconds } => Some(seconds),
            Self::None | Self::Forever => None,
        }
    }
}
