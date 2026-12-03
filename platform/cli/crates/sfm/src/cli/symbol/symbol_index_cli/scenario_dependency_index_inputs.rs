use super::index_source_inputs::source_inputs;
use super::index_source_preflight::preflight_resolved_index_sources;
use super::resolved_index_context::resolve_index_context_from_analysis;
use sfm_build::branch_selector::BranchSelector;
use sfm_build::dependency_sources::SourceProviderFilter;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_java_analysis::java_analysis::DependencySymbolIndexIdentity;
use sfm_java_analysis::java_analysis::DependencySymbolIndexSourceInput;
use sfm_java_analysis::java_analysis::JavaAnalysisContextOutput;

/// Resolve the exact index identity and source inputs used by a CLI scenario.
///
/// This shares the production projection and performs no acquisition or
/// publication. The caller supplies its scoped cache home explicitly.
///
/// # Errors
///
/// Returns an error if the branch, dependency projection, or source preflight
/// cannot be resolved from the supplied scenario inputs.
pub fn scenario_dependency_index_inputs(
    host: &MinecraftToolchainEnvironment,
    branch: &BranchSelector,
    analysis_context: &JavaAnalysisContextOutput,
    cache_home: CacheHome,
    app_home: &AppHome,
) -> eyre::Result<(
    DependencySymbolIndexIdentity,
    Vec<DependencySymbolIndexSourceInput>,
)> {
    let resolved =
        resolve_index_context_from_analysis(host, branch, analysis_context, cache_home, app_home)?;
    let preflight = preflight_resolved_index_sources(&resolved, &SourceProviderFilter::default())?;
    let inputs = source_inputs(&resolved.identity, &preflight)?;
    Ok((resolved.identity, inputs))
}
