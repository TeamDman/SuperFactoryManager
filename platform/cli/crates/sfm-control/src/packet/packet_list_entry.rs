use facet::Facet;
use facet_json::RawJson;

#[derive(Debug, Facet)]
pub(super) struct PacketListEntry<'a> {
    sequence: u64,
    payload_bytes: u32,
    value: RawJson<'a>,
}
