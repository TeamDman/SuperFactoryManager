use super::symbol_server_request_key::SymbolServerRequestKey;

pub(super) struct PreCancelledRequest {
    pub(super) key: SymbolServerRequestKey,
    pub(super) reason: String,
}
