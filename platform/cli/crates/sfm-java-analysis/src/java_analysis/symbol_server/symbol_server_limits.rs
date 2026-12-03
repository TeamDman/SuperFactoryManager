use super::super::DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES;

pub const DEFAULT_SYMBOL_SERVER_MAX_PENDING_DEFINITIONS: usize = 8;
pub const DEFAULT_SYMBOL_SERVER_MAX_PRE_CANCELLED_REQUESTS: usize = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SymbolServerLimits {
    pub max_frame_bytes: usize,
    pub max_pending_definitions: usize,
    pub max_pre_cancelled_requests: usize,
}

impl Default for SymbolServerLimits {
    fn default() -> Self {
        Self {
            max_frame_bytes: DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES,
            max_pending_definitions: DEFAULT_SYMBOL_SERVER_MAX_PENDING_DEFINITIONS,
            max_pre_cancelled_requests: DEFAULT_SYMBOL_SERVER_MAX_PRE_CANCELLED_REQUESTS,
        }
    }
}
