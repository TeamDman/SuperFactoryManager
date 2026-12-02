use super::indexed_declaration::IndexedDeclaration;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolIdentityOutput;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct FieldDeclaration {
    pub(super) declaration: IndexedDeclaration,
    pub(super) value_type: Option<String>,
}

impl FieldDeclaration {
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
