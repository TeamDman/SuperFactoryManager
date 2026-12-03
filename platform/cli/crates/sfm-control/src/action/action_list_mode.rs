use std::str::FromStr;

/// Which registered client actions to include in the catalog.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ActionListMode {
    #[default]
    Available,
    All,
}

impl ActionListMode {
    pub(super) const fn token(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::All => "all",
        }
    }
}

impl FromStr for ActionListMode {
    type Err = eyre::Report;

    fn from_str(value: &str) -> eyre::Result<Self> {
        match value {
            "available" => Ok(Self::Available),
            "all" => Ok(Self::All),
            _ => Err(eyre::eyre!("action list mode must be available or all")),
        }
    }
}
