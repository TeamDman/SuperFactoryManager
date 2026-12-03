use facet::Facet;

#[derive(Debug, Eq, Facet, PartialEq)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
pub(super) enum GenerationValidationStatus {
    NotPerformed,
}
