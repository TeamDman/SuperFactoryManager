use super::target_jar_compare_report::TargetJarCompareReport;
use crate::branch_targets::WorktreeTarget;
use crate::jar_build::CompareOptions;
use crate::jar_build::engine::engine_mappings_compare_artifacts::compare_jars;
use crate::jar_build::engine::engine_mappings_compare_artifacts::resolve_compare_paths_in_minecraft_dir;

pub(in crate::jar_build::engine) fn compare_target(
    options: &CompareOptions,
    target: &WorktreeTarget,
) -> eyre::Result<TargetJarCompareReport> {
    let minecraft_dir = if options.selection.is_projection() {
        target.worktree_path.as_path().to_path_buf()
    } else {
        target
            .worktree_path
            .as_path()
            .join("platform")
            .join("minecraft")
    };
    let paths = resolve_compare_paths_in_minecraft_dir(
        &minecraft_dir,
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
