use super::TargetArgs;
use crate::client::invoke_client_action;
use crate::discovery::discover_instances;
use crate::discovery::select_instance;
use crate::output::CliOutput;
use crate::protocol::STRUCTURED_ACTION_RESULT_CAPABILITY;
use crate::protocol::validate_action_tokens;

pub(super) async fn invoke_structured_action(
    target: TargetArgs,
    action: Vec<String>,
    expected_schema: &str,
    label: &str,
) -> eyre::Result<CliOutput> {
    validate_action_tokens(&action)?;
    let snapshot = discover_instances().await?;
    let selected = select_instance(
        &snapshot,
        target.instance_pid,
        target.instance_id.as_deref(),
    )?;
    eyre::ensure!(
        selected
            .description
            .capabilities
            .iter()
            .any(|capability| capability == STRUCTURED_ACTION_RESULT_CAPABILITY),
        "selected instance does not advertise {STRUCTURED_ACTION_RESULT_CAPABILITY}"
    );
    let result = invoke_client_action(&selected, action).await?;
    eyre::ensure!(
        result.structured_result_present,
        "{label} action returned no structured result"
    );
    eyre::ensure!(
        result.structured_result_schema == expected_schema,
        "{label} action returned schema {}, expected {expected_schema}",
        result.structured_result_schema
    );
    let feedback = if result.feedback.is_empty() {
        "(none)".to_owned()
    } else {
        result.feedback.join("\n- ")
    };
    let text = format!(
        "{label}\nschema: {expected_schema}\ninstance-id: {}\nresult-code: {}\nfeedback:\n- {feedback}\npayload: {}",
        result.instance_id, result.result_code, result.structured_result_json
    );
    CliOutput::structured_json(
        result.structured_result_json,
        text,
        structured_action_exit_code(result.result_code),
    )
}

/// Client actions and manager observation use Brigadier's positive-success result code.
const fn structured_action_exit_code(result_code: i32) -> u8 {
    if result_code > 0 { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structured_action_exit_code_follows_brigadier_success() {
        assert_eq!(structured_action_exit_code(1), 0);
        assert_eq!(structured_action_exit_code(2), 0);
        assert_eq!(structured_action_exit_code(0), 1);
        assert_eq!(structured_action_exit_code(-1), 1);
    }
}
