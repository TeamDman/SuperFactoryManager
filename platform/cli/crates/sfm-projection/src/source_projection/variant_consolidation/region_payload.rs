use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, Ord, PartialEq, PartialOrd)]
#[facet(tag = "kind", content = "value", rename_all = "snake_case")]
#[repr(u8)]
pub enum RegionPayload {
    Membership(bool),
    Text(String),
}
