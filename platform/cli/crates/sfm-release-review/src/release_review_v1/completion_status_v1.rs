use facet::Facet;

#[derive(Clone, Copy, Debug, Eq, Facet, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
pub enum CompletionStatusV1 {
    InProgress,
    ReadyForMaintainerAttestation,
    Complete,
    Stale,
}
