use super::target_diagnostic_counts::TargetDiagnosticCounts;
use crate::branch_targets::WorktreeTarget;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_execute::collect_files_under;
use crate::jar_build::engine::model::BuildPlan;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use std::time::SystemTime;

pub(in crate::jar_build::engine) fn target_diagnostics(
    target: &WorktreeTarget,
    plan: Option<&BuildPlan>,
    started_at: SystemTime,
) -> TargetDiagnosticCounts {
    let cache_dir = plan.map_or_else(
        || target_toolchain_cache_dir(target),
        |plan| plan.cache_dir.clone(),
    );
    let mut diagnostics = scan_target_diagnostic_logs(&cache_dir, started_at);
    if let Some(plan) = plan {
        diagnostics.warnings += plan.warnings.len();
    }
    diagnostics
}

fn target_toolchain_cache_dir(target: &WorktreeTarget) -> PathBuf {
    target
        .worktree_path
        .join("platform")
        .join("minecraft")
        .join("build")
        .join("sfm-toolchain")
}

fn scan_target_diagnostic_logs(cache_dir: &Path, started_at: SystemTime) -> TargetDiagnosticCounts {
    let mut diagnostics = TargetDiagnosticCounts::default();
    let files = match collect_files_under(cache_dir) {
        Ok(files) => files,
        Err(error) => {
            tracing::debug!(target: ENGINE_TRACE_TARGET,
                cache = %cache_dir.display(),
                error = %error,
                "failed to scan target diagnostic logs"
            );
            return diagnostics;
        }
    };

    for path in files {
        if !is_report_diagnostic_log(&path) || !was_modified_for_target_report(&path, started_at) {
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::debug!(target: ENGINE_TRACE_TARGET,
                    path = %path.display(),
                    error = %error,
                    "failed to read target diagnostic log"
                );
                continue;
            }
        };
        let content = String::from_utf8_lossy(&bytes);
        diagnostics.add(diagnostic_counts_from_log_text(&content));
    }

    diagnostics
}

fn is_report_diagnostic_log(path: &Path) -> bool {
    if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("console.log"))
    {
        return true;
    }
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("log"))
}

fn was_modified_for_target_report(path: &Path, started_at: SystemTime) -> bool {
    let threshold = started_at
        .checked_sub(Duration::from_secs(2))
        .unwrap_or(started_at);
    let Ok(metadata) = fs::metadata(path) else {
        return true;
    };
    let Ok(modified) = metadata.modified() else {
        return true;
    };
    modified >= threshold
}

pub(in crate::jar_build::engine) fn diagnostic_counts_from_log_text(
    content: &str,
) -> TargetDiagnosticCounts {
    let mut summary_counts = TargetDiagnosticCounts::default();
    let mut fallback_counts = TargetDiagnosticCounts::default();
    let mut has_warning_summary = false;
    let mut has_error_summary = false;

    for line in content.lines() {
        if let Some(count) = parse_diagnostic_summary(line, "warning", "warnings") {
            summary_counts.warnings += count;
            has_warning_summary = true;
        }
        if let Some(count) = parse_diagnostic_summary(line, "error", "errors") {
            summary_counts.errors += count;
            has_error_summary = true;
        }
        if line_looks_like_warning(line) {
            fallback_counts.warnings += 1;
        }
        if line_looks_like_error(line) {
            fallback_counts.errors += 1;
        }
    }

    TargetDiagnosticCounts {
        warnings: if has_warning_summary {
            summary_counts.warnings
        } else {
            fallback_counts.warnings
        },
        errors: if has_error_summary {
            summary_counts.errors
        } else {
            fallback_counts.errors
        },
    }
}

fn parse_diagnostic_summary(line: &str, singular: &str, plural: &str) -> Option<usize> {
    let mut previous_count = None;
    for token in line.split_whitespace() {
        let token = token.trim_matches(|ch: char| !ch.is_ascii_alphanumeric());
        if token.is_empty() {
            previous_count = None;
            continue;
        }
        if let Some(count) = parse_count_token(token) {
            previous_count = Some(count);
            continue;
        }
        let label = token.to_ascii_lowercase();
        if (label == singular || label == plural) && previous_count.is_some() {
            return previous_count;
        }
        previous_count = None;
    }
    None
}

fn parse_count_token(token: &str) -> Option<usize> {
    token
        .chars()
        .all(|ch| ch.is_ascii_digit())
        .then(|| token.parse().ok())
        .flatten()
}

fn line_looks_like_warning(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    line.contains("warning:") || line.contains("[warning]") || line.contains(" warn ")
}

fn line_looks_like_error(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    line.contains("error:") || line.contains("[error]") || line.contains(" error ")
}
