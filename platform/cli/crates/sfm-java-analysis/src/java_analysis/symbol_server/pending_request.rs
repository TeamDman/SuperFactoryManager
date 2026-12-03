use super::symbol_server_request_key::SymbolServerRequestKey;
use super::symbol_server_request_kind::SymbolServerRequestKind;
use crate::cancellation::CancellationToken;

pub(super) struct PendingRequest {
    pub(super) key: SymbolServerRequestKey,
    pub(super) kind: SymbolServerRequestKind,
    pub(super) cancellation_token: CancellationToken,
    pub(super) terminal_sent: bool,
}
