use facet::Facet;

#[derive(Debug, Eq, Facet, PartialEq)]
#[repr(u8)]
pub(crate) enum NodeStatus {
    Ready,
    Planned,
}
