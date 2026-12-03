use super::PacketActionReport;
use super::packet_action::PACKET_LIST_SCHEMA;
use super::packet_action::invoke_packet_action;
use super::packet_action::validate_packet_session_id;
use crate::InstanceTarget;
use crate::protocol::validate_action_tokens;

/// Validate and execute a packet list operation.
#[derive(Debug)]
pub struct PacketListRequest {
    /// Continue strictly after this sequence number.
    pub after_sequence: Option<u64>,
    /// Return between 1 and 100 retained observations (default 50).
    pub limit: Option<u16>,
    /// Require this exact world-session UUID.
    pub session_id: Option<String>,
    pub target: InstanceTarget,
}

impl PacketListRequest {
    fn action_tokens(&self) -> eyre::Result<Vec<String>> {
        if let Some(after) = self.after_sequence {
            eyre::ensure!(
                i64::try_from(after).is_ok(),
                "after-sequence exceeds the signed 64-bit cursor range"
            );
        }
        if let Some(limit) = self.limit {
            eyre::ensure!(
                (1..=100).contains(&limit),
                "packet list limit must be between 1 and 100"
            );
        }
        if let Some(session) = self.session_id.as_deref() {
            validate_packet_session_id(session)?;
        }

        let mut action = vec!["sfm:packet/list".to_owned()];
        if let Some(after) = self.after_sequence {
            action.extend(["after".to_owned(), after.to_string()]);
        }
        if let Some(limit) = self.limit {
            action.extend(["limit".to_owned(), limit.to_string()]);
        }
        if let Some(session) = &self.session_id {
            action.extend(["session".to_owned(), session.clone()]);
        }
        validate_action_tokens(&action)?;
        Ok(action)
    }

    /// Execute this request against the selected live game.
    ///
    /// # Errors
    ///
    /// Returns an error if validation, discovery, or the packet action fails.
    pub async fn execute(self) -> eyre::Result<PacketActionReport> {
        let action = self.action_tokens()?;
        invoke_packet_action(action, &self.target, PACKET_LIST_SCHEMA, "list").await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_list_builds_after_limit_and_session_tokens() {
        let list = PacketListRequest {
            after_sequence: Some(7),
            limit: Some(2),
            session_id: Some("123e4567-e89b-12d3-a456-426614174000".to_owned()),
            target: InstanceTarget::default(),
        };
        assert_eq!(
            list.action_tokens().expect("packet list tokens"),
            [
                "sfm:packet/list",
                "after",
                "7",
                "limit",
                "2",
                "session",
                "123e4567-e89b-12d3-a456-426614174000",
            ]
        );
    }
}
