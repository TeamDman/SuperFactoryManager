#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum VersionPart {
    Number(u64),
    Text(String),
}

impl VersionPart {
    pub(super) fn from_text(text: &str) -> Self {
        text.parse::<u64>()
            .map_or_else(|_| Self::Text(text.to_string()), Self::Number)
    }
}
