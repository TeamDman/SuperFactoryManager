use super::JavaLiveFieldDefinition;
use super::JavaLiveMethodDefinition;
use super::JavaSymbolIndex;
use crate::java_analysis::JavaAnalysisContextOutput;
use crate::java_analysis::JavaAnalysisDiagnosticOutput;
use crate::java_analysis::JavaFileFactIdentity;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use std::collections::BTreeSet;

/// Rich declaration surface retained by the warm linker. Unlike the portable
/// dependency body, this keeps member types needed to resolve chained
/// expressions without reparsing every live source file.
#[derive(Clone, Debug)]
pub(crate) struct JavaLiveDefinitionSurface {
    pub(crate) context: JavaAnalysisContextOutput,
    pub(crate) files: Vec<JavaFileFactIdentity>,
    pub(crate) types: Vec<JavaSymbolDefinitionOutput>,
    pub(crate) fields: Vec<JavaLiveFieldDefinition>,
    pub(crate) methods: Vec<JavaLiveMethodDefinition>,
    pub(crate) diagnostics: Vec<JavaAnalysisDiagnosticOutput>,
}

impl JavaLiveDefinitionSurface {
    pub(crate) fn into_index(self) -> JavaSymbolIndex {
        let mut definitions = self.types;
        definitions.extend(self.fields.into_iter().map(|field| field.definition));
        definitions.extend(self.methods.into_iter().map(|method| method.definition));
        JavaSymbolIndex::from_linked_definitions(
            self.context,
            &self.files,
            definitions,
            self.diagnostics,
        )
    }

    pub(super) fn source_sets(&self) -> BTreeSet<String> {
        self.types
            .iter()
            .map(|definition| definition.identifier_span.source_set.clone())
            .chain(
                self.fields
                    .iter()
                    .map(|field| field.definition.identifier_span.source_set.clone()),
            )
            .chain(
                self.methods
                    .iter()
                    .map(|method| method.definition.identifier_span.source_set.clone()),
            )
            .collect()
    }
}
