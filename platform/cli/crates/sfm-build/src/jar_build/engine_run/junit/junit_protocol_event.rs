use super::junit_finished_test::JunitFinishedTest;
use super::junit_test_info::JunitTestInfo;
use crate::jar_build::JunitSummary;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use eyre::Context as _;

pub(super) const JUNIT_EVENT_PREFIX: &str = "SFM_JUNIT\t";

#[derive(Clone, Debug)]
pub(super) enum JunitProtocolEvent {
    Test(JunitTestInfo),
    Started(JunitTestInfo),
    Skipped {
        info: JunitTestInfo,
        reason: String,
    },
    Output {
        stream: String,
        info: JunitTestInfo,
        line: String,
    },
    Finished(JunitFinishedTest),
    Summary(JunitSummary),
    ListSummary {
        count: u64,
    },
    RunnerError {
        message: String,
        stack_trace: String,
    },
}

pub(super) fn parse_junit_protocol_line(line: &str) -> Option<eyre::Result<JunitProtocolEvent>> {
    let rest = line.strip_prefix(JUNIT_EVENT_PREFIX)?;
    Some(parse_junit_protocol_event(rest))
}

fn parse_junit_protocol_event(rest: &str) -> eyre::Result<JunitProtocolEvent> {
    let mut parts = rest.split('\t');
    let event = parts
        .next()
        .ok_or_else(|| eyre::eyre!("JUnit protocol line did not include an event name"))?;
    let fields = parts
        .map(decode_junit_protocol_field)
        .collect::<eyre::Result<Vec<_>>>()?;
    match event {
        "test" => {
            expect_junit_field_count(event, &fields, 4)?;
            Ok(JunitProtocolEvent::Test(junit_info_from_fields(&fields, 0)))
        }
        "started" => {
            expect_junit_field_count(event, &fields, 4)?;
            Ok(JunitProtocolEvent::Started(junit_info_from_fields(
                &fields, 0,
            )))
        }
        "skipped" => {
            expect_junit_field_count(event, &fields, 5)?;
            Ok(JunitProtocolEvent::Skipped {
                info: junit_info_from_fields(&fields, 0),
                reason: fields[4].clone(),
            })
        }
        "output" => {
            expect_junit_field_count(event, &fields, 6)?;
            Ok(JunitProtocolEvent::Output {
                stream: fields[0].clone(),
                info: junit_info_from_fields(&fields, 1),
                line: fields[5].clone(),
            })
        }
        "finished" => {
            expect_junit_field_count(event, &fields, 8)?;
            Ok(JunitProtocolEvent::Finished(JunitFinishedTest {
                info: junit_info_from_fields(&fields, 0),
                status: fields[4].clone(),
                throwable_type: fields[5].clone(),
                throwable_message: fields[6].clone(),
                stack_trace: fields[7].clone(),
            }))
        }
        "summary" => {
            expect_junit_field_count(event, &fields, 8)?;
            Ok(JunitProtocolEvent::Summary(JunitSummary {
                tests_found: parse_junit_u64(event, "tests_found", &fields[0])?,
                tests_started: parse_junit_u64(event, "tests_started", &fields[1])?,
                tests_succeeded: parse_junit_u64(event, "tests_succeeded", &fields[2])?,
                tests_failed: parse_junit_u64(event, "tests_failed", &fields[3])?,
                tests_skipped: parse_junit_u64(event, "tests_skipped", &fields[4])?,
                tests_aborted: parse_junit_u64(event, "tests_aborted", &fields[5])?,
                containers_found: parse_junit_u64(event, "containers_found", &fields[6])?,
                containers_failed: parse_junit_u64(event, "containers_failed", &fields[7])?,
            }))
        }
        "list_summary" => {
            expect_junit_field_count(event, &fields, 1)?;
            Ok(JunitProtocolEvent::ListSummary {
                count: parse_junit_u64(event, "count", &fields[0])?,
            })
        }
        "runner_error" => {
            expect_junit_field_count(event, &fields, 2)?;
            Ok(JunitProtocolEvent::RunnerError {
                message: fields[0].clone(),
                stack_trace: fields[1].clone(),
            })
        }
        _ => {
            eyre::bail!("Unknown JUnit protocol event: {event}");
        }
    }
}

fn decode_junit_protocol_field(field: &str) -> eyre::Result<String> {
    let bytes = BASE64_STANDARD
        .decode(field)
        .wrap_err("Failed to decode JUnit protocol field as base64")?;
    String::from_utf8(bytes).wrap_err("JUnit protocol field was not UTF-8")
}

fn expect_junit_field_count(event: &str, fields: &[String], expected: usize) -> eyre::Result<()> {
    if fields.len() != expected {
        eyre::bail!(
            "JUnit protocol event {event} expected {expected} field(s), got {}",
            fields.len()
        );
    }
    Ok(())
}

fn junit_info_from_fields(fields: &[String], offset: usize) -> JunitTestInfo {
    JunitTestInfo {
        unique_id: fields[offset].clone(),
        display_name: fields[offset + 1].clone(),
        legacy_name: fields[offset + 2].clone(),
        source_path: fields[offset + 3].clone(),
    }
}

fn parse_junit_u64(event: &str, field: &str, value: &str) -> eyre::Result<u64> {
    value
        .parse::<u64>()
        .wrap_err_with(|| format!("JUnit protocol event {event} field {field} was not a number"))
}
