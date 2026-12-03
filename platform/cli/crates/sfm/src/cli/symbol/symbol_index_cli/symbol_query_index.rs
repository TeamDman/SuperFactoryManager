use sfm_java_analysis::java_analysis::DependencySymbolIndexQueryOutput;
use sfm_java_analysis::java_analysis::JavaAnalysisDiagnosticOutput;
use sfm_java_analysis::java_analysis::JavaSymbolIndex;

pub(in crate::cli::symbol) struct SymbolQueryIndex {
    pub index: JavaSymbolIndex,
    pub dependency_index: Option<DependencySymbolIndexQueryOutput>,
    pub project_diagnostics: Vec<JavaAnalysisDiagnosticOutput>,
    pub project_incomplete: bool,
}
