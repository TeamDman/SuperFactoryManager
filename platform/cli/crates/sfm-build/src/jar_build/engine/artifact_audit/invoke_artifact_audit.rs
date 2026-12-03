use super::artifact_audit_execution_summary::ArtifactAuditExecutionSummary;
use super::artifact_audit_report_format::emit_artifact_audit_report;
use super::artifact_audit_report_format::finish_artifact_audit_summary;
use super::artifact_audit_report_format::write_artifact_audit_reports;
use super::audit_artifact_lockfile::audit_artifacts_for_target;
use crate::branch_targets::WorktreeTarget;
use crate::branch_targets::select_required_worktree_targets;
use crate::cancellation::CancellationToken;
use crate::jar_build::ArtifactAuditOptions;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::TargetArtifactAuditReport;
use crate::jar_build::engine::targets::TargetFailure;
use crate::jar_build::engine::targets::execute_parallel_targets;

#[tracing::instrument(target = "sfm_build::jar_build::engine", 
    level = "info",
    skip_all,
    fields(
        branch = %options.branch,
        require_portable_artifacts = options.require_portable_artifacts,
        error_action = %options.error_action,
        parallelism = %options.parallelism,
    )
)]
pub(crate) fn invoke_artifact_audit(
    options: &ArtifactAuditOptions,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    let targets = select_required_worktree_targets(&options.branch, &options.app_home)?;
    cancellation_token.bail_if_cancelled()?;
    let total = targets.len();
    let ArtifactAuditExecutionSummary { reports, failures } =
        execute_artifact_audit_targets(options, targets, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;
    write_artifact_audit_reports(&reports, options.report_json.as_deref())?;
    finish_artifact_audit_summary(total, &reports, &failures)
}

fn execute_artifact_audit_targets(
    options: &ArtifactAuditOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<ArtifactAuditExecutionSummary> {
    let Some(limit) = options.parallelism.limit() else {
        return execute_artifact_audit_targets_sequential(options, targets, cancellation_token);
    };
    execute_artifact_audit_targets_parallel(options, targets, limit, cancellation_token)
}

fn execute_artifact_audit_targets_sequential(
    options: &ArtifactAuditOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<ArtifactAuditExecutionSummary> {
    let mut reports = Vec::new();
    let mut failures = Vec::new();
    for target in targets {
        cancellation_token.bail_if_cancelled()?;
        let _target_span = tracing::info_span!(target: ENGINE_TRACE_TARGET,
            "sfm_jar_artifact_audit_target",
            branch = %target.branch,
            worktree = %target.worktree_path.display(),
        )
        .entered();
        record_artifact_audit_result(
            &target,
            audit_artifacts_for_target(options, &target, cancellation_token),
            &mut reports,
            &mut failures,
        );
        cancellation_token.bail_if_cancelled()?;

        if !failures.is_empty() && !options.error_action.should_continue() {
            break;
        }
    }

    Ok(ArtifactAuditExecutionSummary { reports, failures })
}

fn execute_artifact_audit_targets_parallel(
    options: &ArtifactAuditOptions,
    targets: Vec<WorktreeTarget>,
    limit: usize,
    cancellation_token: &CancellationToken,
) -> eyre::Result<ArtifactAuditExecutionSummary> {
    execute_parallel_targets(
        targets,
        "sfm_jar_artifact_audit_target",
        options.error_action,
        limit,
        cancellation_token,
        |target, cancellation_token| {
            let result = audit_artifacts_for_target(options, target, cancellation_token);
            let failed = result.as_ref().map_or(true, |report| !report.report.passed);
            (result, failed)
        },
        |results| {
            let mut summary = ArtifactAuditExecutionSummary::default();
            for (target, result) in results {
                record_artifact_audit_result(
                    &target,
                    result,
                    &mut summary.reports,
                    &mut summary.failures,
                );
            }
            cancellation_token.bail_if_cancelled()?;
            Ok(summary)
        },
    )
}

fn record_artifact_audit_result(
    target: &WorktreeTarget,
    result: eyre::Result<TargetArtifactAuditReport>,
    reports: &mut Vec<TargetArtifactAuditReport>,
    failures: &mut Vec<TargetFailure>,
) {
    match result {
        Ok(report) => {
            emit_artifact_audit_report(&report.report);
            if !report.report.passed {
                failures.push(TargetFailure::from_message(
                    target,
                    "Artifact audit found verification errors.",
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
