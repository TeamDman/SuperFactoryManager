use crate::java_analysis::JavaAnalysisDiagnosticOutput;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolUsageOutput;

pub(super) type CollectedFileUsages = (
    Vec<JavaSymbolUsageOutput>,
    Vec<JavaAnalysisDiagnosticOutput>,
    Vec<JavaSymbolDefinitionOutput>,
    u64,
);
