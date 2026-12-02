use facet::Facet;

#[derive(Clone, Copy, Debug, Eq, Facet, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
pub enum SelectorEvaluationStatusV1 {
    Exact,
    Relocated,
    ContentChanged,
    Ambiguous,
    Missing,
    Invalid,
    ScopeMissing,
}
