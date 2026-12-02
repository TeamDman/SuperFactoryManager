use std::ops::Range;

#[derive(Clone, Debug)]
pub(super) struct RawFieldDeclaration {
    pub(super) owner: String,
    pub(super) name_node_range: Range<usize>,
    pub(super) declaration_range: Range<usize>,
    pub(super) raw_type: String,
    pub(super) file_index: usize,
}
