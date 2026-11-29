use crate::cli::TargetArgs;
use crate::cli::packet::packet_action::PACKET_LIST_SCHEMA;
use crate::cli::packet::packet_action::invoke_packet_action;
use crate::cli::packet::packet_action::validate_packet_session_id;
use crate::output::CliOutput;
use crate::protocol::validate_action_tokens;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct PacketListArgs {
    /// Continue strictly after this sequence number.
    #[facet(default, args::named)]
    pub after_sequence: Option<u64>,
    /// Return between 1 and 100 retained observations (default 50).
    #[facet(default, args::named)]
    pub limit: Option<u16>,
    /// Require this exact world-session UUID.
    #[facet(default, args::named)]
    pub session_id: Option<String>,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl PacketListArgs {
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

    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let action = self.action_tokens()?;
        invoke_packet_action(action, self.target, PACKET_LIST_SCHEMA, "list").await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_list_builds_after_limit_and_session_tokens() {
        let list = PacketListArgs {
            after_sequence: Some(7),
            limit: Some(2),
            session_id: Some("123e4567-e89b-12d3-a456-426614174000".to_owned()),
            target: TargetArgs::default(),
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
