use super::example::Example;

pub(super) enum SourcePiece<'a> {
    Common(String),
    Conditional {
        region_id: String,
        examples: Vec<Example<'a, String>>,
    },
}
