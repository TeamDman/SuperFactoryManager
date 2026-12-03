use super::source_variant::SourceVariant;

#[derive(Clone)]
pub(super) struct Example<'a, T> {
    pub(super) variant: &'a SourceVariant,
    pub(super) value: T,
}
