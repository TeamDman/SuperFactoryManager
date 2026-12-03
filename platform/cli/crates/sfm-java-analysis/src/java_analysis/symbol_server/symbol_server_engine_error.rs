#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SymbolServerEngineError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

impl SymbolServerEngineError {
    #[must_use]
    pub fn new(code: impl Into<String>, message: impl Into<String>, retryable: bool) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            retryable,
        }
    }
}
