use facet::Facet;
use facet_json::RawJson;

#[derive(Debug, Facet)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Facet reflects each field in the packet schema."
)]
pub(super) struct PacketSendPayload<'a> {
    pub(super) schema: String,
    pub(super) status: String,
    session_id_present: bool,
    session_id: String,
    requested_session_id_present: bool,
    requested_session_id: String,
    dimension: String,
    x: i32,
    y: i32,
    z: i32,
    side_present: bool,
    side: String,
    value: RawJson<'a>,
    pub(super) local_transport_accepted: bool,
}
