use super::compare_execution_summary::CompareExecutionSummary;
use super::compare_report_format::finish_compare_summary;
use super::compare_target::compare_target;
use super::target_jar_compare_report::TargetJarCompareReport;
use crate::branch_targets::WorktreeTarget;
use crate::branch_targets::select_required_worktree_targets;
use crate::cancellation::CancellationToken;
use crate::jar_build::CompareOptions;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_mappings_compare_artifacts::emit_compare_report;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_compare_reports;
use crate::jar_build::engine::targets::TargetFailure;
use crate::jar_build::engine::targets::execute_parallel_targets;

#[tracing::instrument(target = "sfm_build::jar_build::engine", 
    level = "info",
    skip_all,
    fields(
        branch = %options.branch,
        strict_manifest = options.strict_manifest,
        error_action = %options.error_action,
        parallelism = %options.parallelism,
    )
)]
pub(crate) fn invoke_compare(
    options: &CompareOptions,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    let targets = select_required_worktree_targets(&options.branch, &options.app_home)?;
    cancellation_token.bail_if_cancelled()?;
    if targets.len() == 1 {
        return invoke_single_target_compare(options, &targets[0], cancellation_token);
    }

    if options.gradle_jar.is_some() || options.rust_jar.is_some() {
        eyre::bail!(
            "--gradle-jar and --rust-jar overrides can only be used when --branch selects one target."
        );
    }

    let total = targets.len();
    let CompareExecutionSummary { reports, failures } =
        execute_compare_targets(options, targets, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;
    write_compare_reports(&reports, options.report_json.as_deref())?;
    finish_compare_summary(total, &reports, &failures)
}

fn execute_compare_targets(
    options: &CompareOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<CompareExecutionSummary> {
    let Some(limit) = options.parallelism.limit() else {
        return execute_compare_targets_sequential(options, targets, cancellation_token);
    };
    execute_compare_targets_parallel(options, targets, limit, cancellation_token)
}

fn execute_compare_targets_sequential(
    options: &CompareOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<CompareExecutionSummary> {
    let mut reports = Vec::new();
    let mut failures = Vec::new();
    for target in targets {
        cancellation_token.bail_if_cancelled()?;
        let _target_span = tracing::info_span!(target: ENGINE_TRACE_TARGET,
            "sfm_jar_compare_target",
            branch = %target.branch,
            worktree = %target.worktree_path.display(),
        )
        .entered();
        record_compare_result(
            &target,
            compare_target(options, &target),
            &mut reports,
            &mut failures,
        );
        cancellation_token.bail_if_cancelled()?;

        if !failures.is_empty() && !options.error_action.should_continue() {
            break;
        }
    }

    Ok(CompareExecutionSummary { reports, failures })
}

fn execute_compare_targets_parallel(
    options: &CompareOptions,
    targets: Vec<WorktreeTarget>,
    limit: usize,
    cancellation_token: &CancellationToken,
) -> eyre::Result<CompareExecutionSummary> {
    execute_parallel_targets(
        targets,
        "sfm_jar_compare_target",
        options.error_action,
        limit,
        cancellation_token,
        |target, _cancellation_token| {
            let result = compare_target(options, target);
            let failed = result
                .as_ref()
                .map_or(true, |report| !report.report.matches);
            (result, failed)
        },
        |results| {
            let mut summary = CompareExecutionSummary::default();
            for (target, result) in results {
                record_compare_result(&target, result, &mut summary.reports, &mut summary.failures);
            }
            cancellation_token.bail_if_cancelled()?;
            Ok(summary)
        },
    )
}

fn record_compare_result(
    target: &WorktreeTarget,
    result: eyre::Result<TargetJarCompareReport>,
    reports: &mut Vec<TargetJarCompareReport>,
    failures: &mut Vec<TargetFailure>,
) {
    match result {
        Ok(report) => {
            emit_compare_report(&report.report);
            if !report.report.matches {
                failures.push(TargetFailure::from_message(
                    target,
                    "Jar comparison found normalized differences.",
                ));
            }
            reports.push(report);
        }
        Err(error) => {
            tracing::error!(target: ENGINE_TRACE_TARGET, error = %error, "target_failed");
            failures.push(TargetFailure::new(target, &error));
        }
    }
}

#[tracing::instrument(target = "sfm_build::jar_build::engine", 
    level = "info",
    skip_all,
    fields(
        branch = %target.branch,
        worktree = %target.worktree_path.display(),
    )
)]
fn invoke_single_target_compare(
    options: &CompareOptions,
    target: &WorktreeTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    let report = compare_target(options, target)?;
    cancellation_token.bail_if_cancelled()?;

    emit_compare_report(&report.report);
    let matches = report.report.matches;
    write_compare_reports(&[report], options.report_json.as_deref())?;

    if matches {
        Ok(())
    } else {
        eyre::bail!("Jar comparison found normalized differences.");
    }
}
