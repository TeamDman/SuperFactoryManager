use super::dependency_source_sets::add_dependency_source_sets;
use crate::java_analysis::DefinitionAtPositionResult;
use crate::java_analysis::DependencyJavaSymbolIndexBody;
use crate::java_analysis::JavaAnalysisContextOutput;
use crate::java_analysis::UsageAtPositionResult;
use crate::java_analysis::syntax::JAVA_PARSER_FINGERPRINT;

pub(crate) fn normalize_definition_at_position_context(
    mut context: JavaAnalysisContextOutput,
    dependencies: Option<&DependencyJavaSymbolIndexBody>,
    result: &mut DefinitionAtPositionResult,
) {
    if let Some(dependencies) = dependencies {
        add_dependency_source_sets(&mut context, dependencies);
    }
    JAVA_PARSER_FINGERPRINT.clone_into(&mut context.parser_fingerprint);
    context
        .index_fingerprint
        .clone_from(&result.context.index_fingerprint);
    result.context = context;
}

pub(crate) fn normalize_usage_at_position_context(
    mut context: JavaAnalysisContextOutput,
    dependencies: Option<&DependencyJavaSymbolIndexBody>,
    result: &mut UsageAtPositionResult,
) {
    if let Some(dependencies) = dependencies {
        add_dependency_source_sets(&mut context, dependencies);
    }
    JAVA_PARSER_FINGERPRINT.clone_into(&mut context.parser_fingerprint);
    context
        .index_fingerprint
        .clone_from(&result.context.index_fingerprint);
    result.context = context;
}
