use super::target_execution_report::TargetExecutionReport;
use super::target_failure::TargetFailure;
use crate::branch_targets::BranchName;
use crate::colour::stable_color;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use color_eyre::owo_colors::OwoColorize;
use std::time::Duration;

pub(in crate::jar_build::engine) fn finish_target_summary(
    action_name: &str,
    total: usize,
    succeeded: usize,
    failures: &[TargetFailure],
    reports: &[TargetExecutionReport],
) -> eyre::Result<()> {
    if total > 1 || !failures.is_empty() {
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "{action_name} target summary: {succeeded}/{total} succeeded, {} failed.",
            failures.len()
        );
    }
    emit_target_report_matrix(action_name, reports);

    if failures.is_empty() {
        return Ok(());
    }

    tracing::info!(target: ENGINE_TRACE_TARGET, "{}", target_report_separator());
    for failure in failures {
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "Failed target {} ({}): {}",
            format_branch_name(&failure.branch),
            failure.worktree_path.display(),
            failure.error
        );
    }

    eyre::bail!(
        "{action_name} failed for {} of {total} target(s).",
        failures.len()
    );
}

fn emit_target_report_matrix(action_name: &str, reports: &[TargetExecutionReport]) {
    if reports.is_empty() {
        return;
    }

    let branch_width = reports
        .iter()
        .map(|report| report.branch.to_string().len())
        .max()
        .unwrap_or("branch".len())
        .max("branch".len());
    tracing::info!(target: ENGINE_TRACE_TARGET, "{action_name} target report:");
    tracing::info!(target: ENGINE_TRACE_TARGET, "{}", format_report_header(branch_width));
    for report in reports {
        let failed = report.bail_message.is_some();
        let duration = format_report_duration(report.duration);
        let message = report
            .bail_message
            .as_deref()
            .map_or_default(report_message);
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "{}",
            format!(
                "{}  {}  {}  {}  {}  {}",
                format_branch_cell(&report.branch, branch_width),
                format_status_cell(failed),
                format!("{duration:>9}"),
                format_warning_count_cell(report.warning_count),
                format_error_count_cell(report.error_count),
                format_report_message_cell(&message, failed),
            )
        );
    }
}

fn format_report_header(branch_width: usize) -> String {
    format!(
        "{}  {}  {}  {}  {}  {}",
        format!("{:<branch_width$}", "branch", branch_width = branch_width).dimmed(),
        format!("{:<6}", "status").dimmed(),
        format!("{:>9}", "time").dimmed(),
        format!("{:>8}", "warnings").dimmed(),
        format!("{:>6}", "errors").dimmed(),
        "message".dimmed(),
    )
}

fn format_branch_name(branch: &BranchName) -> String {
    let branch = branch.to_string();
    branch.color(stable_color(&branch)).bold().to_string()
}

fn format_branch_cell(branch: &BranchName, width: usize) -> String {
    let branch = branch.to_string();
    format!("{branch:<width$}")
        .color(stable_color(&branch))
        .bold()
        .to_string()
}

fn format_status_cell(failed: bool) -> String {
    if failed {
        format!("{:<6}", "failed").red().bold().to_string()
    } else {
        format!("{:<6}", "ok").green().bold().to_string()
    }
}

fn format_warning_count_cell(count: usize) -> String {
    let text = format!("{count:>8}");
    if count == 0 {
        text.dimmed().to_string()
    } else {
        text.yellow().bold().to_string()
    }
}

fn format_error_count_cell(count: usize) -> String {
    let text = format!("{count:>6}");
    if count == 0 {
        text.dimmed().to_string()
    } else {
        text.red().bold().to_string()
    }
}

fn format_report_message_cell(message: &str, failed: bool) -> String {
    if failed {
        message.red().to_string()
    } else if message.is_empty() {
        message.dimmed().to_string()
    } else {
        message.to_string()
    }
}

fn target_report_separator() -> String {
    "-".repeat(96).dimmed().to_string()
}

fn format_report_duration(duration: Duration) -> String {
    let millis = duration.as_millis();
    if millis < 1_000 {
        return format!("{millis}ms");
    }
    if millis < 60_000 {
        let tenths = (millis + 50) / 100;
        return format!("{}.{:01}s", tenths / 10, tenths % 10);
    }
    let seconds = millis / 1_000;
    format!("{}m{:02}s", seconds / 60, seconds % 60)
}

fn report_message(message: &str) -> String {
    const MESSAGE_LIMIT: usize = 180;
    let joined = message
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    if joined.chars().count() <= MESSAGE_LIMIT {
        return joined;
    }
    let mut truncated = joined
        .chars()
        .take(MESSAGE_LIMIT.saturating_sub(3))
        .collect::<String>();
    truncated.push_str("...");
    truncated
}
