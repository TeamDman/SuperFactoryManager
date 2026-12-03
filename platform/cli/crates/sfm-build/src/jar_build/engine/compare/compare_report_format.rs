use super::target_jar_compare_report::TargetJarCompareReport;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::targets::TargetFailure;

pub(in crate::jar_build::engine) fn finish_compare_summary(
    total: usize,
    reports: &[TargetJarCompareReport],
    failures: &[TargetFailure],
) -> eyre::Result<()> {
    if total > 1 || !failures.is_empty() {
        let matched = reports
            .iter()
            .filter(|report| report.report.matches)
            .count();
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "jar compare target summary: {matched}/{total} matched, {} failed.",
            failures.len()
        );
    }

    if failures.is_empty() {
        return Ok(());
    }

    for failure in failures {
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "Failed target {} ({}): {}",
            failure.branch,
            failure.worktree_path.display(),
            failure.error
        );
    }

    eyre::bail!(
        "jar compare failed for {} of {total} target(s).",
        failures.len()
    );
}
