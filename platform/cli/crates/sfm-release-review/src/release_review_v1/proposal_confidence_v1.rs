use facet::Facet;

#[derive(Clone, Copy, Debug, Eq, Facet, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
pub enum ProposalConfidenceV1 {
    Exact,
    Conservative,
    Unavailable,
}
