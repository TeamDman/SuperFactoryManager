use facet::Facet;

#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[facet(tag = "kind", rename_all = "snake_case")]
#[repr(u8)]
pub enum RegionKind {
    Membership,
    Content { ordinal: usize },
}
