#[derive(Clone, Debug)]
pub(super) enum TypeResolutionFailure {
    Unresolved(String),
    Ambiguous {
        name: String,
        source_indices: Vec<usize>,
    },
    Inaccessible(String),
}
