use super::junit_execution_report::JunitExecutionReport;
use super::junit_finished_test::JunitFinishedTest;
use super::junit_test_info::JunitTestInfo;
use crate::jar_build::RunTestAction;
use crate::jar_build::RunTestOptions;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;

pub(super) fn emit_junit_terminal_summary(
    plan: &BuildPlan,
    test_options: &RunTestOptions,
    report: &JunitExecutionReport,
) {
    let _span =
        tracing::info_span!(target: ENGINE_TRACE_TARGET, "junit_terminal_summary", branch = %plan.target_label()).entered();
    let source = "java-tool";
    let process = "junit-test";
    match test_options.action {
        RunTestAction::Compile => {
            tracing::info!(target: ENGINE_TRACE_TARGET,
                source,
                process,
                "Compiled test source set; no JUnit launch requested."
            );
        }
        RunTestAction::List => {
            let count = report
                .list_count
                .unwrap_or(report.listed_tests.len() as u64);
            tracing::info!(target: ENGINE_TRACE_TARGET, source, process, "Discovered {count} JUnit tests.");
        }
        RunTestAction::Run => {
            if let Some(summary) = report.summary.as_ref() {
                tracing::info!(target: ENGINE_TRACE_TARGET,
                    source,
                    process,
                    "JUnit tests: {} found, {} started, {} passed, {} failed, {} skipped, {} aborted; {} containers found, {} containers failed.",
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
        }
    }
}

pub(super) fn trace_junit_test_list_entry(plan: &BuildPlan, info: &JunitTestInfo) {
    let _span =
        tracing::info_span!(target: ENGINE_TRACE_TARGET, "junit_test_list_entry", branch = %plan.target_label()).entered();
    let source = "java-tool";
    let process = "junit-test";
    let test = info.label();
    let test_uri = info.uri();
    tracing::info!(target: ENGINE_TRACE_TARGET,
        source,
        process,
        test = %test,
        test_uri = %test_uri,
        "{test}"
    );
}

pub(super) fn trace_junit_test_line(
    plan: &BuildPlan,
    info: &JunitTestInfo,
    stream: &str,
    line: &str,
) {
    let _span = tracing::info_span!(target: ENGINE_TRACE_TARGET, "junit_test_output", branch = %plan.target_label()).entered();
    let source = "java-tool";
    let process = "junit-test";
    let test = info.label();
    let test_uri = info.uri();
    tracing::info!(target: ENGINE_TRACE_TARGET,
        source,
        process,
        stream = %stream,
        test = %test,
        test_uri = %test_uri,
        "{line}"
    );
}

pub(super) fn trace_junit_test_failure(plan: &BuildPlan, failure: &JunitFinishedTest) {
    let _span = tracing::info_span!(target: ENGINE_TRACE_TARGET, "junit_test_failure", branch = %plan.target_label()).entered();
    let source = "java-tool";
    let process = "junit-test";
    let stream = "stderr";
    let test = failure.info.label();
    let test_uri = failure.info.uri();
    let message = if failure.throwable_message.is_empty() {
        failure.throwable_type.as_str()
    } else {
        failure.throwable_message.as_str()
    };
    tracing::error!(target: ENGINE_TRACE_TARGET,
        source,
        process,
        stream,
        test = %test,
        test_uri = %test_uri,
        "JUnit test failed ({}) {message}",
        failure.status
    );
    for line in failure.stack_trace.lines() {
        tracing::error!(target: ENGINE_TRACE_TARGET,
            source,
            process,
            stream,
            test = %test,
            test_uri = %test_uri,
            "{line}"
        );
    }
}
