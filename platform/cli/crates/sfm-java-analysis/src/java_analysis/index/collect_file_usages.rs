use super::collected_file_usages::CollectedFileUsages;
use super::java_index_model::JavaIndexModel;
use super::usage_collector::collect_file_usages_with_limits;
use crate::cancellation::CancellationToken;
use crate::java_analysis::JavaAnalysisDiagnosticOutput;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolIdentityOutput;
use crate::java_analysis::JavaSymbolUsageOutput;
use eyre::Result;
use std::collections::BTreeSet;

pub(super) fn collect_file_usages(
    model: &JavaIndexModel,
    file_index: usize,
) -> (
    Vec<JavaSymbolUsageOutput>,
    Vec<JavaAnalysisDiagnosticOutput>,
    Vec<JavaSymbolDefinitionOutput>,
) {
    let (usages, diagnostics, definitions, _) =
        collect_file_usages_with_limits(model, file_index, None, None, None, None);
    (usages, diagnostics, definitions)
}

pub(super) fn collect_selected_file_usages(
    model: &JavaIndexModel,
    file_index: usize,
    selected_targets: &BTreeSet<JavaSymbolIdentityOutput>,
    usage_limit: usize,
    diagnostic_limit: usize,
    cancellation_token: &CancellationToken,
) -> Result<CollectedFileUsages> {
    let collected = collect_file_usages_with_limits(
        model,
        file_index,
        Some(selected_targets),
        Some(usage_limit),
        Some(diagnostic_limit),
        Some(cancellation_token),
    );
    cancellation_token.bail_if_cancelled()?;
    Ok(collected)
}
