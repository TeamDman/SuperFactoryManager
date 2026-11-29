use crate::cli::packet::packet_list_entry::PacketListEntry;
use facet::Facet;

#[derive(Debug, Facet)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Facet reflects each field in the packet schema."
)]
pub(super) struct PacketListPayload<'a> {
    pub(super) schema: String,
    pub(super) status: String,
    session_id_present: bool,
    session_id: String,
    requested_session_id_present: bool,
    requested_session_id: String,
    requested_after_sequence_present: bool,
    requested_after_sequence: u64,
    oldest_sequence: u64,
    newest_sequence: u64,
    retained_entry_count: u32,
    retained_payload_bytes: u32,
    pub(super) continuity: String,
    pub(super) entries: Vec<PacketListEntry<'a>>,
    next_after_sequence: u64,
    has_more: bool,
}
