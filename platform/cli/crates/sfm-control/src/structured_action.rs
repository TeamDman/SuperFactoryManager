use crate::InstanceTarget;
use crate::client::invoke_client_action;
use crate::protocol::STRUCTURED_ACTION_RESULT_CAPABILITY;
use crate::protocol::SfmControlInvokeClientActionResult;
use crate::protocol::validate_action_tokens;

pub(crate) async fn invoke_structured_action(
    target: &InstanceTarget,
    action: Vec<String>,
    expected_schema: &str,
    label: &str,
) -> eyre::Result<SfmControlInvokeClientActionResult> {
    validate_action_tokens(&action)?;
    let selected = target.discover().await?;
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
    Ok(result)
}
