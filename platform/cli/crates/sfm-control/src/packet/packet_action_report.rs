use crate::StructuredJsonReport;

/// A validated packet action payload and its packet-specific status.
#[derive(Debug)]
pub struct PacketActionReport {
    pub status: String,
    pub payload: StructuredJsonReport,
}
