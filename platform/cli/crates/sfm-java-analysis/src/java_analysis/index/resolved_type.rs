#[derive(Clone, Debug)]
pub(super) struct ResolvedType {
    pub(super) qualified_name: String,
    pub(super) source_indices: Vec<usize>,
}
