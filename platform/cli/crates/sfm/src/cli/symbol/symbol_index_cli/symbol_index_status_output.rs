use super::index_commands::acquisition_commands;
use super::index_commands::render_refresh_command;
use super::resolved_index_context::ResolvedIndexContext;
use facet::Facet;
use sfm_build::branch_selector::BranchSelector;
use sfm_build::dependency_sources::SourcePreflight;
use sfm_java_analysis::java_analysis::DependencySymbolIndexCompleteness;
use sfm_java_analysis::java_analysis::DependencySymbolIndexCounts;
use sfm_java_analysis::java_analysis::DependencySymbolIndexProbe;
use sfm_java_analysis::java_analysis::DependencySymbolIndexProbeStatus;

pub const SYMBOL_INDEX_STATUS_SCHEMA: &str = "sfm.symbol-index-status/1";

#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct SymbolIndexStatusOutput {
    pub schema: String,
    pub operation: String,
    pub branch: String,
    pub status: DependencySymbolIndexProbeStatus,
    pub completeness: DependencySymbolIndexCompleteness,
    pub expected_identity: String,
    pub portable_path: String,
    pub path: String,
    pub reason: String,
    pub refresh_command: String,
    pub acquisition_commands: Vec<String>,
    pub counts: Option<DependencySymbolIndexCounts>,
}

pub(super) fn status_output(
    operation: &str,
    branch: &BranchSelector,
    resolved: &ResolvedIndexContext,
    probe: &DependencySymbolIndexProbe,
    completeness: DependencySymbolIndexCompleteness,
    counts: Option<DependencySymbolIndexCounts>,
    preflight: &SourcePreflight,
) -> eyre::Result<SymbolIndexStatusOutput> {
    let project_root = resolved
        .inventory
        .target
        .branch
        .as_str()
        .starts_with("project:")
        .then(|| resolved.inventory.lockfile_path.parent())
        .flatten();
    let cache_root = Some(resolved.cache_home.0.as_path());
    let acquisition_commands = acquisition_commands(preflight, branch, project_root, cache_root)?;
    Ok(SymbolIndexStatusOutput {
        schema: SYMBOL_INDEX_STATUS_SCHEMA.to_owned(),
        operation: operation.to_owned(),
        branch: branch.0.clone(),
        status: probe.status,
        completeness,
        expected_identity: resolved.identity.digest.clone(),
        portable_path: probe.layout.portable.root.clone(),
        path: probe.layout.concrete.root.display().to_string(),
        reason: probe.reason.clone(),
        refresh_command: render_refresh_command(branch, project_root, cache_root)?,
        acquisition_commands,
        counts,
    })
}

pub(super) const fn status_for_probe(status: DependencySymbolIndexProbeStatus) -> u8 {
    match status {
        DependencySymbolIndexProbeStatus::Ready => 0,
        DependencySymbolIndexProbeStatus::Missing
        | DependencySymbolIndexProbeStatus::Stale
        | DependencySymbolIndexProbeStatus::Partial => 5,
    }
}
