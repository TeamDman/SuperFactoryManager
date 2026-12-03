use super::artifact_audit_severity::ArtifactAuditSeverity;
use super::target_artifact_audit_report::TargetArtifactAuditReport;
use crate::jar_build::engine::ArtifactAuditReport;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::targets::TargetFailure;
use eyre::Context;
use std::fs;
use std::path::Path;

pub(in crate::jar_build::engine) fn emit_artifact_audit_report(report: &ArtifactAuditReport) {
    tracing::info!(target: ENGINE_TRACE_TARGET,
        "Artifact audit: {} verified, {} error(s), {} warning(s), {} non-portable artifact(s).",
        report.verified_artifacts,
        report.error_count,
        report.warning_count,
        report.non_portable_artifacts
    );
    for issue in &report.issues {
        match issue.severity {
            ArtifactAuditSeverity::Error => tracing::error!(target: ENGINE_TRACE_TARGET,
                "{} [{}] {}",
                issue.kind.label(),
                issue.path.display(),
                issue.message
            ),
            ArtifactAuditSeverity::Warning => tracing::warn!(target: ENGINE_TRACE_TARGET,
                "{} [{}] {}",
                issue.kind.label(),
                issue.path.display(),
                issue.message
            ),
        }
    }
}

pub(in crate::jar_build::engine) fn finish_artifact_audit_summary(
    total: usize,
    reports: &[TargetArtifactAuditReport],
    failures: &[TargetFailure],
) -> eyre::Result<()> {
    if total > 1 || !failures.is_empty() {
        let passed = reports.iter().filter(|report| report.report.passed).count();
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "jar audit-artifacts target summary: {passed}/{total} passed, {} failed.",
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
        "jar audit-artifacts failed for {} of {total} target(s).",
        failures.len()
    );
}

pub(in crate::jar_build::engine) fn write_artifact_audit_reports(
    reports: &[TargetArtifactAuditReport],
    requested_path: Option<&Path>,
) -> eyre::Result<()> {
    let Some(path) = requested_path else {
        return Ok(());
    };

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = if reports.len() == 1 {
        facet_json::to_string_pretty(&reports[0].report)?
    } else {
        facet_json::to_string_pretty(reports)?
    };
    fs::write(path, json).wrap_err_with(|| format!("Failed to write {}", path.display()))?;
    Ok(())
}
