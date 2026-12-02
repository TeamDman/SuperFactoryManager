use super::JavaDependencyResolutionDefinition;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolIdentityOutput;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum IndexedDeclaration {
    Report(Box<JavaSymbolDefinitionOutput>),
    Resolution(JavaDependencyResolutionDefinition),
}

impl IndexedDeclaration {
    pub(super) fn symbol(&self) -> &JavaSymbolIdentityOutput {
        match self {
            Self::Report(output) => &output.symbol,
            Self::Resolution(definition) => &definition.symbol,
        }
    }

    pub(super) fn source_set(&self) -> &str {
        match self {
            Self::Report(output) => &output.identifier_span.source_set,
            Self::Resolution(definition) => &definition.source_set,
        }
    }

    pub(super) fn output(&self) -> Option<&JavaSymbolDefinitionOutput> {
        match self {
            Self::Report(output) => Some(output.as_ref()),
            Self::Resolution(_) => None,
        }
    }
}
