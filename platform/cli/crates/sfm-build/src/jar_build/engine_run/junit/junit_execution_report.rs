use super::super::process::cancellable_output::CancellableOutput;
use super::super::process::launch_streaming::trace_subprocess_line;
use super::junit_captured_output::JunitCapturedOutput;
use super::junit_event_log::write_junit_event_console_log;
use super::junit_finished_test::JunitFinishedTest;
use super::junit_protocol_event::JunitProtocolEvent;
use super::junit_protocol_event::parse_junit_protocol_line;
use super::junit_reporting::emit_junit_terminal_summary;
use super::junit_reporting::trace_junit_test_failure;
use super::junit_reporting::trace_junit_test_line;
use super::junit_reporting::trace_junit_test_list_entry;
use super::junit_test_info::JunitTestInfo;
use crate::jar_build::JunitSummary;
use crate::jar_build::RunTestOptions;
use crate::jar_build::engine::BuildPlan;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Default)]
pub(super) struct JunitExecutionReport {
    pub(super) summary: Option<JunitSummary>,
    pub(super) list_count: Option<u64>,
    pub(super) listed_tests: Vec<JunitTestInfo>,
    pub(super) failures: Vec<JunitFinishedTest>,
    pub(super) runner_errors: Vec<String>,
    pub(super) protocol_errors: Vec<String>,
    pub(super) non_protocol_stdout: Vec<String>,
    pub(super) child_stderr: Vec<String>,
}

impl JunitExecutionReport {
    pub(in crate::jar_build::engine::engine_run) fn has_failed_tests_or_containers(&self) -> bool {
        self.summary
            .as_ref()
            .is_some_and(|s| s.tests_failed > 0 || s.containers_failed > 0)
    }
    pub(in crate::jar_build::engine::engine_run) fn summary_message(&self) -> String {
        if let Some(summary) = self.summary.as_ref() {
            return format!(
                "{} found, {} started, {} passed, {} failed, {} skipped, {} aborted; {} containers found, {} containers failed",
                summary.tests_found,
                summary.tests_started,
                summary.tests_succeeded,
                summary.tests_failed,
                summary.tests_skipped,
                summary.tests_aborted,
                summary.containers_found,
                summary.containers_failed
            );
        }
        if let Some(count) = self.list_count {
            return format!("{count} discovered");
        }
        "no JUnit summary received".to_string()
    }
}

pub(super) fn process_junit_event_output(
    plan: &BuildPlan,
    test_options: &RunTestOptions,
    console_log: &Path,
    output: &CancellableOutput,
    duration_ms: u128,
) -> eyre::Result<JunitExecutionReport> {
    let mut report = JunitExecutionReport::default();
    let mut events = Vec::new();
    let mut captured_outputs: BTreeMap<String, Vec<JunitCapturedOutput>> = BTreeMap::new();
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        match parse_junit_protocol_line(line) {
            Some(Ok(event)) => {
                process_junit_event(
                    plan,
                    test_options,
                    &mut report,
                    &mut captured_outputs,
                    &event,
                );
                events.push(event);
            }
            Some(Err(error)) => report.protocol_errors.push(error.to_string()),
            None => report.non_protocol_stdout.push(line.to_string()),
        }
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    report
        .child_stderr
        .extend(stderr.lines().map(ToString::to_string));

    if test_options.no_capture || !output.status.success() {
        for line in &report.non_protocol_stdout {
            trace_subprocess_line("java-tool", "junit-test", "stdout", line);
        }
        for line in &report.child_stderr {
            trace_subprocess_line("java-tool", "junit-test", "stderr", line);
        }
    }

    emit_junit_terminal_summary(plan, test_options, &report);
    write_junit_event_console_log(console_log, output, duration_ms, &events, &report)?;
    Ok(report)
}

fn process_junit_event(
    plan: &BuildPlan,
    test_options: &RunTestOptions,
    report: &mut JunitExecutionReport,
    captured_outputs: &mut BTreeMap<String, Vec<JunitCapturedOutput>>,
    event: &JunitProtocolEvent,
) {
    match event {
        JunitProtocolEvent::Test(info) => {
            report.listed_tests.push(info.clone());
            trace_junit_test_list_entry(plan, info);
        }
        JunitProtocolEvent::Started(_) => {}
        JunitProtocolEvent::Skipped { info, reason } => {
            if test_options.no_capture {
                trace_junit_test_line(plan, info, "stdout", &format!("skipped: {reason}"));
            }
        }
        JunitProtocolEvent::Output { stream, info, line } => {
            captured_outputs
                .entry(info.key())
                .or_default()
                .push(JunitCapturedOutput {
                    stream: stream.clone(),
                    line: line.clone(),
                });
            if test_options.no_capture {
                trace_junit_test_line(plan, info, stream, line);
            }
        }
        JunitProtocolEvent::Finished(finished) => {
            if finished.status != "SUCCESSFUL" {
                if !test_options.no_capture {
                    for captured in captured_outputs
                        .get(&finished.info.key())
                        .into_iter()
                        .flat_map(|outputs| outputs.iter())
                    {
                        trace_junit_test_line(
                            plan,
                            &finished.info,
                            &captured.stream,
                            &captured.line,
                        );
                    }
                }
                trace_junit_test_failure(plan, finished);
                report.failures.push(finished.clone());
            }
        }
        JunitProtocolEvent::Summary(summary) => {
            report.summary = Some(summary.clone());
        }
        JunitProtocolEvent::ListSummary { count } => {
            report.list_count = Some(*count);
        }
        JunitProtocolEvent::RunnerError {
            message,
            stack_trace,
        } => {
            report.runner_errors.push(message.clone());
            let info = JunitTestInfo::default();
            trace_junit_test_line(plan, &info, "stderr", message);
            for line in stack_trace.lines() {
                trace_junit_test_line(plan, &info, "stderr", line);
            }
        }
    }
}

#[cfg(test)]
mod junit_container_failure_regression {
    use super::JunitExecutionReport;
    use super::JunitSummary;
    #[test]
    fn failed_class_setup_cannot_be_reported_as_success_without_failed_methods() {
        let report = JunitExecutionReport {
            summary: Some(JunitSummary {
                tests_found: 5,
                tests_started: 0,
                containers_found: 3,
                containers_failed: 1,
                ..JunitSummary::default()
            }),
            ..JunitExecutionReport::default()
        };
        assert!(report.has_failed_tests_or_containers());
        assert!(report.summary_message().contains("0 started"));
        assert!(report.summary_message().contains("1 containers failed"));
        let report = JunitExecutionReport {
            summary: Some(JunitSummary {
                tests_found: 5,
                tests_started: 5,
                tests_succeeded: 5,
                containers_found: 3,
                ..JunitSummary::default()
            }),
            ..JunitExecutionReport::default()
        };
        assert!(!report.has_failed_tests_or_containers());
    }
}
