use crate::java_analysis::JavaSymbolIdentityOutput;

/// A dependency declaration used only while resolving another source shard.
///
/// Unlike [`JavaSymbolDefinitionOutput`](crate::java_analysis::JavaSymbolDefinitionOutput), this deliberately carries no source
/// spans or report confidence. Private dependency-index workers can therefore
/// load the global resolution surface without expanding every compact record
/// into a synthetic report declaration.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct JavaDependencyResolutionDefinition {
    pub(crate) symbol: JavaSymbolIdentityOutput,
    pub(crate) source_set: String,
}
