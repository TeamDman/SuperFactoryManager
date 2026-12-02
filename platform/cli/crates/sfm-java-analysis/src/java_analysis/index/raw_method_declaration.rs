use crate::java_analysis::JavaSymbolKind;
use std::ops::Range;

#[derive(Clone, Debug)]
pub(super) struct RawMethodDeclaration {
    pub(super) owner: String,
    pub(super) name: String,
    pub(super) name_node_range: Range<usize>,
    pub(super) declaration_range: Range<usize>,
    pub(super) raw_parameter_types: Vec<String>,
    pub(super) raw_return_type: String,
    pub(super) kind: JavaSymbolKind,
    pub(super) file_index: usize,
}
