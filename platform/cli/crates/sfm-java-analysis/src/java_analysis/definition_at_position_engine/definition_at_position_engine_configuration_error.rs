use std::error::Error as StdError;
use std::fmt::Display;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

#[derive(Debug, Eq, PartialEq)]
pub enum DefinitionAtPositionEngineConfigurationError {
    ZeroMaximumFactEntries,
    ZeroMaximumFactBytes,
}

impl Display for DefinitionAtPositionEngineConfigurationError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::ZeroMaximumFactEntries => {
                f.write_str("definition engine maximum fact entries must be positive")
            }
            Self::ZeroMaximumFactBytes => {
                f.write_str("definition engine maximum fact bytes must be positive")
            }
        }
    }
}

impl StdError for DefinitionAtPositionEngineConfigurationError {}
