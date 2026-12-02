use super::indexed_declaration::IndexedDeclaration;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolIdentityOutput;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct MethodDeclaration {
    pub(super) declaration: IndexedDeclaration,
    pub(super) parameter_types: Vec<String>,
    pub(super) return_type: Option<String>,
}

impl MethodDeclaration {
    pub(super) fn symbol(&self) -> &JavaSymbolIdentityOutput {
        self.declaration.symbol()
    }

    pub(super) fn source_set(&self) -> &str {
        self.declaration.source_set()
    }

    pub(super) fn output(&self) -> Option<&JavaSymbolDefinitionOutput> {
        self.declaration.output()
    }
}
