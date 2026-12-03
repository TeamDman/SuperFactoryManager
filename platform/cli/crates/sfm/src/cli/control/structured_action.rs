use crate::cli::output::CliOutput;
use sfm_control::StructuredJsonReport;

pub(super) fn structured_output(
    report: StructuredJsonReport,
    label: &str,
) -> eyre::Result<CliOutput> {
    let exit_code = report.exit_code();
    render_report(report, label, "", exit_code)
}

pub(super) fn packet_output(
    report: StructuredJsonReport,
    action_name: &str,
    status: &str,
) -> eyre::Result<CliOutput> {
    render_report(
        report,
        &format!("packet-action: {action_name}"),
        &format!("status: {status}\n"),
        0,
    )
}

fn render_report(
    report: StructuredJsonReport,
    label: &str,
    status_line: &str,
    exit_code: u8,
) -> eyre::Result<CliOutput> {
    let feedback = if report.feedback.is_empty() {
        "(none)".to_owned()
    } else {
        report.feedback.join("\n- ")
    };
    let text = format!(
        "{label}\nschema: {}\n{status_line}instance-id: {}\nresult-code: {}\nfeedback:\n- {feedback}\npayload: {}",
        report.schema, report.instance_id, report.result_code, report.json
    );
    CliOutput::structured_json(report.json, text, exit_code)
}
