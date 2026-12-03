use std::error::Error as StdError;
use std::fmt;
use std::io::Error as IoError;

#[derive(Debug)]
pub enum SymbolServerProtocolError {
    Io(IoError),
    TruncatedHeader {
        received: usize,
    },
    TruncatedPayload {
        expected: usize,
        received: usize,
    },
    EmptyFrame,
    FrameTooLarge {
        length: usize,
        maximum: usize,
    },
    FrameLengthOverflow {
        length: usize,
    },
    Encode(String),
    Decode(String),
    SchemaMismatch {
        expected: &'static str,
        actual: String,
    },
}

impl fmt::Display for SymbolServerProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "symbol-server frame I/O failed: {error}"),
            Self::TruncatedHeader { received } => write!(
                f,
                "symbol-server frame header ended after {received} of 4 bytes"
            ),
            Self::TruncatedPayload { expected, received } => write!(
                f,
                "symbol-server frame payload ended after {received} of {expected} bytes"
            ),
            Self::EmptyFrame => f.write_str("symbol-server frame payload is empty"),
            Self::FrameTooLarge { length, maximum } => write!(
                f,
                "symbol-server frame length {length} exceeds maximum {maximum}"
            ),
            Self::FrameLengthOverflow { length } => write!(
                f,
                "symbol-server frame length {length} cannot be represented by u32"
            ),
            Self::Encode(message) => {
                write!(f, "could not encode symbol-server JSON: {message}")
            }
            Self::Decode(message) => {
                write!(f, "could not decode symbol-server JSON: {message}")
            }
            Self::SchemaMismatch { expected, actual } => write!(
                f,
                "symbol-server frame schema `{actual}` does not match `{expected}`"
            ),
        }
    }
}

impl StdError for SymbolServerProtocolError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<IoError> for SymbolServerProtocolError {
    fn from(error: IoError) -> Self {
        Self::Io(error)
    }
}
