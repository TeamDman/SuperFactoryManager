use std::str::FromStr;

/// A Log4j severity threshold for reading recent records.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LogLevel {
    Trace,
    Debug,
    #[default]
    Info,
    Warn,
    Error,
    Fatal,
    All,
}

impl LogLevel {
    pub(super) const fn token(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
            Self::Fatal => "fatal",
            Self::All => "all",
        }
    }
}

impl FromStr for LogLevel {
    type Err = eyre::Report;

    fn from_str(value: &str) -> eyre::Result<Self> {
        match value.to_ascii_lowercase().as_str() {
            "trace" => Ok(Self::Trace),
            "debug" => Ok(Self::Debug),
            "info" => Ok(Self::Info),
            "warn" => Ok(Self::Warn),
            "error" => Ok(Self::Error),
            "fatal" => Ok(Self::Fatal),
            "all" => Ok(Self::All),
            _ => Err(eyre::eyre!("--log-filter must be a Log4j level")),
        }
    }
}
