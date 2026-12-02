use crate::java_analysis::JavaAnalysisDiagnosticOutput;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolUsageOutput;
use crate::java_analysis::syntax::JavaSyntaxFile;

/// One parsed editor snapshot resolved against the immutable workspace symbol
/// surface. Interaction-map generation consumes this value directly so a
/// document is not reparsed once per token or glyph.
pub(crate) struct JavaResolvedInteractionDocument {
    pub(crate) syntax: JavaSyntaxFile,
    pub(crate) usages: Vec<JavaSymbolUsageOutput>,
    pub(crate) local_definitions: Vec<JavaSymbolDefinitionOutput>,
    pub(crate) diagnostics: Vec<JavaAnalysisDiagnosticOutput>,
}
