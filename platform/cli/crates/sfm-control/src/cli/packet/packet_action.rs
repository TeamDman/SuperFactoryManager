use crate::cli::TargetArgs;
use crate::cli::packet::packet_list_payload::PacketListPayload;
use crate::cli::packet::packet_send_payload::PacketSendPayload;
use crate::client::invoke_client_action;
use crate::discovery::discover_instances;
use crate::discovery::select_instance;
use crate::output::CliOutput;
use crate::protocol::STRUCTURED_ACTION_RESULT_CAPABILITY;
use crate::protocol::validate_action_tokens;
use facet_json::from_str_borrowed;

pub(super) const PACKET_LIST_SCHEMA: &str = "sfm.packet.list/1";
pub(super) const PACKET_SEND_SCHEMA: &str = "sfm.packet.send/1";

pub(super) async fn invoke_packet_action(
    action: Vec<String>,
    target: TargetArgs,
    expected_schema: &str,
    action_name: &str,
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
        "packet {action_name} action returned no structured result"
    );
    eyre::ensure!(
        result.structured_result_schema == expected_schema,
        "packet {action_name} action returned schema {}, expected {expected_schema}",
        result.structured_result_schema
    );
    let status = validate_packet_action_payload(expected_schema, &result.structured_result_json)?;
    let feedback = if result.feedback.is_empty() {
        "(none)".to_owned()
    } else {
        result.feedback.join("\n- ")
    };
    let text = format!(
        "packet-action: {action_name}\nschema: {expected_schema}\nstatus: {status}\ninstance-id: {}\nresult-code: {}\nfeedback:\n- {feedback}\npayload: {}",
        result.instance_id, result.result_code, result.structured_result_json
    );
    CliOutput::structured_json(result.structured_result_json, text, 0)
}

fn validate_packet_action_payload(schema: &str, json: &str) -> eyre::Result<String> {
    match schema {
        PACKET_LIST_SCHEMA => {
            let payload: PacketListPayload<'_> = from_str_borrowed(json).map_err(|failure| {
                eyre::eyre!("invalid {PACKET_LIST_SCHEMA} payload: {failure}")
            })?;
            eyre::ensure!(
                payload.schema == PACKET_LIST_SCHEMA,
                "packet list payload schema mismatch"
            );
            eyre::ensure!(
                matches!(
                    payload.status.as_str(),
                    "ok" | "no_session" | "session_changed"
                ),
                "packet list payload has unknown status"
            );
            eyre::ensure!(
                payload.entries.len() <= 100,
                "packet list payload exceeds page limit"
            );
            eyre::ensure!(
                matches!(
                    payload.continuity.as_str(),
                    "CONTIGUOUS"
                        | "EVICTED_GAP"
                        | "SESSION_CHANGED"
                        | "CURSOR_AHEAD"
                        | "no_session"
                ),
                "packet list payload has unknown continuity"
            );
            Ok(payload.status)
        }
        PACKET_SEND_SCHEMA => {
            let payload: PacketSendPayload<'_> = from_str_borrowed(json).map_err(|failure| {
                eyre::eyre!("invalid {PACKET_SEND_SCHEMA} payload: {failure}")
            })?;
            eyre::ensure!(
                payload.schema == PACKET_SEND_SCHEMA,
                "packet send payload schema mismatch"
            );
            eyre::ensure!(
                matches!(
                    payload.status.as_str(),
                    "send_attempted" | "effects_disabled" | "session_changed" | "no_session"
                ),
                "packet send payload has unknown status"
            );
            eyre::ensure!(
                payload.local_transport_accepted == (payload.status == "send_attempted"),
                "packet send payload local transport status is inconsistent"
            );
            Ok(payload.status)
        }
        _ => Err(eyre::eyre!("unsupported packet action schema {schema}")),
    }
}

pub(super) fn validate_packet_session_id(session: &str) -> eyre::Result<()> {
    let valid = session.len() == 36
        && session.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        });
    eyre::ensure!(valid, "packet session id must be a UUID");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_payload_contracts_are_typed_and_status_consistent() {
        let list = r#"{
            "schema":"sfm.packet.list/1",
            "status":"ok",
            "session_id_present":true,
            "session_id":"123e4567-e89b-12d3-a456-426614174000",
            "requested_session_id_present":false,
            "requested_session_id":"",
            "requested_after_sequence_present":false,
            "requested_after_sequence":0,
            "oldest_sequence":1,
            "newest_sequence":1,
            "retained_entry_count":1,
            "retained_payload_bytes":7,
            "continuity":"CONTIGUOUS",
            "entries":[{"sequence":1,"payload_bytes":7,"value":{"x":1}}],
            "next_after_sequence":1,
            "has_more":false
        }"#;
        assert_eq!(
            validate_packet_action_payload(PACKET_LIST_SCHEMA, list).expect("list payload"),
            "ok"
        );

        let send = r#"{
            "schema":"sfm.packet.send/1",
            "status":"send_attempted",
            "session_id_present":true,
            "session_id":"123e4567-e89b-12d3-a456-426614174000",
            "requested_session_id_present":false,
            "requested_session_id":"",
            "dimension":"minecraft:overworld",
            "x":0,
            "y":64,
            "z":0,
            "side_present":false,
            "side":"",
            "value":[null,true,42],
            "local_transport_accepted":true
        }"#;
        assert_eq!(
            validate_packet_action_payload(PACKET_SEND_SCHEMA, send).expect("send payload"),
            "send_attempted"
        );
        let inconsistent = send.replace(
            "\"local_transport_accepted\":true",
            "\"local_transport_accepted\":false",
        );
        drop(validate_packet_action_payload(PACKET_SEND_SCHEMA, &inconsistent).unwrap_err());
    }
}
