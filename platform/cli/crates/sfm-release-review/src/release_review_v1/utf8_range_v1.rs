use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, Ord, PartialEq, PartialOrd)]
#[facet(deny_unknown_fields)]
pub struct Utf8RangeV1 {
    pub start_byte: usize,
    pub end_byte: usize,
}
