use std::error::Error;
use std::fmt::Display;
use std::fmt::Formatter;
use std::fmt::{self};
use std::io::Error as IoError;

#[derive(Debug)]
pub enum GitDomainError {
    Io {
        operation: String,
        source: IoError,
    },
    Git {
        operation: String,
        status_code: Option<i32>,
        stderr: String,
    },
    Parse {
        stream: &'static str,
        detail: String,
    },
    Invariant {
        detail: String,
    },
}

impl Display for GitDomainError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { operation, source } => {
                write!(f, "{operation} failed: {source}")
            }
            Self::Git {
                operation,
                status_code: Some(code),
                stderr,
            } => write!(f, "{operation} failed with status {code}: {stderr}"),
            Self::Git {
                operation,
                status_code: None,
                stderr,
            } => write!(f, "{operation} failed: {stderr}"),
            Self::Parse { stream, detail } => {
                write!(f, "could not parse Git {stream}: {detail}")
            }
            Self::Invariant { detail } => f.write_str(detail),
        }
    }
}

impl Error for GitDomainError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Git { .. } | Self::Parse { .. } | Self::Invariant { .. } => None,
        }
    }
}
