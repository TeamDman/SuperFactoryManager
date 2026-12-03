use std::error::Error;
use std::fmt;
use std::fmt::Display;
use std::fmt::Formatter;

/// A stable parse failure suitable for machine-readable diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplorerParseError {
    /// Stable diagnostic code.
    pub code: &'static str,
    /// Human-readable explanation.
    pub message: String,
    /// Byte offset in the submitted canonical text.
    pub offset: usize,
}

impl ExplorerParseError {
    pub(super) fn new(code: &'static str, message: impl Into<String>, offset: usize) -> Self {
        Self {
            code,
            message: message.into(),
            offset,
        }
    }
}

impl Display for ExplorerParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}: {}", self.code, self.offset, self.message)
    }
}

impl Error for ExplorerParseError {}
