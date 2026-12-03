use facet::Facet;

#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct ReviewedLineRange {
    pub start: usize,
    pub end: usize,
}
