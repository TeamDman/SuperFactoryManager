use super::target_jar_compare_report::TargetJarCompareReport;
use crate::branch_targets::WorktreeTarget;
use crate::jar_build::CompareOptions;
use crate::jar_build::engine::engine_mappings_compare_artifacts::compare_jars;
use crate::jar_build::engine::engine_mappings_compare_artifacts::resolve_compare_paths;

pub(in crate::jar_build::engine) fn compare_target(
    options: &CompareOptions,
    target: &WorktreeTarget,
) -> eyre::Result<TargetJarCompareReport> {
    let paths = resolve_compare_paths(
        target.worktree_path.as_path(),
        options.gradle_jar.as_deref(),
        options.rust_jar.as_deref(),
    )?;
    let report = compare_jars(&paths.gradle_jar, &paths.rust_jar, options.strict_manifest)?;
    Ok(TargetJarCompareReport {
        branch_name: target.branch.clone(),
        worktree_path: target.worktree_path.as_path().to_path_buf(),
        report,
    })
}
