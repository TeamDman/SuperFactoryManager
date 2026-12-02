use super::super::process::cancellable_output::CancellableOutput;
use super::junit_event_runner::JUNIT_EVENT_RUNNER_MAIN_CLASS;
use super::junit_execution_report::JunitExecutionReport;
use super::junit_protocol_event::JUNIT_EVENT_PREFIX;
use super::junit_protocol_event::JunitProtocolEvent;
use super::junit_protocol_event::parse_junit_protocol_line;
use crate::jar_build::JunitSummary;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use eyre::Context as _;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

pub(super) fn write_junit_event_console_log(
    log_path: &Path,
    output: &CancellableOutput,
    duration_ms: u128,
    events: &[JunitProtocolEvent],
    report: &JunitExecutionReport,
) -> eyre::Result<()> {
    let mut log = String::new();
    writeln!(log, "tool=junit-test")?;
    writeln!(log, "main={JUNIT_EVENT_RUNNER_MAIN_CLASS}")?;
    writeln!(log, "status={}", output.status)?;
    writeln!(log, "cancelled={}", output.cancelled)?;
    writeln!(log, "duration_ms={duration_ms}")?;
    writeln!(log, "summary={}", report.summary_message())?;
    writeln!(log)?;
    writeln!(log, "--- events ---")?;
    for event in events {
        write_junit_event_log_line(&mut log, event)?;
    }
    if !report.non_protocol_stdout.is_empty() {
        writeln!(log)?;
        writeln!(log, "--- non-protocol stdout ---")?;
        for line in &report.non_protocol_stdout {
            writeln!(log, "{line}")?;
        }
    }
    if !report.child_stderr.is_empty() {
        writeln!(log)?;
        writeln!(log, "--- child stderr ---")?;
        for line in &report.child_stderr {
            writeln!(log, "{line}")?;
        }
    }
    fs::write(log_path, log).wrap_err_with(|| format!("Failed to write {}", log_path.display()))
}

fn write_junit_event_log_line(log: &mut String, event: &JunitProtocolEvent) -> eyre::Result<()> {
    match event {
        JunitProtocolEvent::Test(info) => {
            writeln!(log, "test {}", info.label())?;
        }
        JunitProtocolEvent::Started(info) => {
            writeln!(log, "started {}", info.label())?;
        }
        JunitProtocolEvent::Skipped { info, reason } => {
            writeln!(log, "skipped {}: {reason}", info.label())?;
        }
        JunitProtocolEvent::Output { stream, info, line } => {
            writeln!(log, "{stream} {}: {line}", info.label())?;
        }
        JunitProtocolEvent::Finished(finished) => {
            writeln!(
                log,
                "finished {}: {}",
                finished.info.label(),
                finished.status
            )?;
            if !finished.throwable_type.is_empty() {
                writeln!(
                    log,
                    "  failure_type={}\n  failure_message={}",
                    finished.throwable_type, finished.throwable_message
                )?;
                writeln!(log, "{}", finished.stack_trace)?;
            }
        }
        JunitProtocolEvent::Summary(summary) => {
            // Retain the canonical machine summary as well as its human rendering.
            // Consumers must preserve started and failed-container counts exactly.
            let fields = [
                summary.tests_found,
                summary.tests_started,
                summary.tests_succeeded,
                summary.tests_failed,
                summary.tests_skipped,
                summary.tests_aborted,
                summary.containers_found,
                summary.containers_failed,
            ];
            write!(log, "{JUNIT_EVENT_PREFIX}summary")?;
            for count in fields {
                write!(log, "\t{}", BASE64_STANDARD.encode(count.to_string()))?;
            }
            writeln!(log)?;
            writeln!(
                log,
                "summary: {} found, {} passed, {} failed, {} skipped, {} aborted",
                summary.tests_found,
                summary.tests_succeeded,
                summary.tests_failed,
                summary.tests_skipped,
                summary.tests_aborted
            )?;
            writeln!(
                log,
                "containers: {} found, {} failed",
                summary.containers_found, summary.containers_failed
            )?;
        }
        JunitProtocolEvent::ListSummary { count } => {
            writeln!(log, "list_summary: {count} discovered")?;
        }
        JunitProtocolEvent::RunnerError {
            message,
            stack_trace,
        } => {
            writeln!(log, "runner_error: {message}")?;
            writeln!(log, "{stack_trace}")?;
        }
    }
    Ok(())
}

/// # Errors
/// Returns an error if the log does not contain exactly one valid `JUnit` summary.
pub fn junit_summary_from_log(log: &str) -> eyre::Result<JunitSummary> {
    let mut result = None;
    for line in log.lines() {
        if let Some(event) = parse_junit_protocol_line(line)
            && let JunitProtocolEvent::Summary(summary) = event?
        {
            eyre::ensure!(result.is_none(), "duplicate JUnit summary refused");
            result = Some(summary);
        }
    }
    result.ok_or_else(|| eyre::eyre!("JUnit summary missing"))
}

#[cfg(test)]
mod junit_persisted_summary_regression {
    use super::JunitProtocolEvent;
    use super::JunitSummary;
    use super::junit_summary_from_log;
    use super::write_junit_event_log_line;
    #[test]
    fn exported_console_retains_unstarted_tests_and_failed_containers() {
        let expected = JunitSummary {
            tests_found: 5,
            tests_started: 0,
            containers_found: 3,
            containers_failed: 1,
            ..JunitSummary::default()
        };
        let mut log = String::new();
        write_junit_event_log_line(&mut log, &JunitProtocolEvent::Summary(expected)).unwrap();
        let actual = junit_summary_from_log(&log).unwrap();
        assert_eq!(actual.tests_found, 5);
        assert_eq!(actual.tests_started, 0);
        assert_eq!(actual.containers_found, 3);
        assert_eq!(actual.containers_failed, 1);
        drop(junit_summary_from_log(&format!("{log}{log}")).unwrap_err());
    }
}
