use std::error::Error as StdError;
use std::fmt;

#[derive(Debug, Eq, PartialEq)]
pub enum SymbolServerConfigurationError {
    BlankServerName,
    BlankServerVersion,
    ZeroMaximumFrameBytes,
    FrameMaximumExceedsU32,
    ZeroMaximumPendingDefinitions,
    ZeroMaximumPreCancelledRequests,
    InvalidWorkspace,
}

impl fmt::Display for SymbolServerConfigurationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BlankServerName => f.write_str("symbol-server name must not be blank"),
            Self::BlankServerVersion => f.write_str("symbol-server version must not be blank"),
            Self::ZeroMaximumFrameBytes => {
                f.write_str("symbol-server maximum frame bytes must be positive")
            }
            Self::FrameMaximumExceedsU32 => {
                f.write_str("symbol-server maximum frame bytes must be representable by u32")
            }
            Self::ZeroMaximumPendingDefinitions => {
                f.write_str("symbol-server maximum pending definitions must be positive")
            }
            Self::ZeroMaximumPreCancelledRequests => {
                f.write_str("symbol-server maximum pre-cancelled requests must be positive")
            }
            Self::InvalidWorkspace => f.write_str("symbol-server workspace identity is invalid"),
        }
    }
}

impl StdError for SymbolServerConfigurationError {}
