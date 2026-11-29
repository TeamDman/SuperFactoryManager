use crate::cli::TargetArgs;
use crate::cli::dimension_resource_location::validate_dimension_resource_location;
use crate::cli::packet::packet_action::PACKET_SEND_SCHEMA;
use crate::cli::packet::packet_action::invoke_packet_action;
use crate::cli::packet::packet_action::validate_packet_session_id;
use crate::output::CliOutput;
use crate::protocol::MAX_PACKET_VALUE_JSON_BYTES;
use crate::protocol::validate_action_tokens;
use facet::Facet;
use facet_json::RawJson;
use facet_json::from_str_borrowed;
use figue as args;

#[derive(Debug, Facet)]
pub struct PacketSendArgs {
    /// Exact target dimension resource location, such as minecraft:overworld.
    #[facet(args::positional)]
    pub dimension: String,
    #[facet(args::positional)]
    pub x: i32,
    #[facet(args::positional)]
    pub y: i32,
    #[facet(args::positional)]
    pub z: i32,
    /// One bounded generic SFM JSON value.
    #[facet(args::positional)]
    pub value_json: String,
    /// Optional exact Forge capability side.
    #[facet(default, args::named)]
    pub side: Option<String>,
    /// Require this exact world-session UUID.
    #[facet(default, args::named)]
    pub session_id: Option<String>,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl PacketSendArgs {
    fn action_tokens(&self) -> eyre::Result<Vec<String>> {
        validate_dimension_resource_location(&self.dimension)?;
        eyre::ensure!(
            self.value_json.len() <= MAX_PACKET_VALUE_JSON_BYTES,
            "packet value JSON exceeds {MAX_PACKET_VALUE_JSON_BYTES} UTF-8 bytes"
        );
        let _: RawJson<'_> = from_str_borrowed(self.value_json.trim())
            .map_err(|failure| eyre::eyre!("packet value JSON is malformed: {failure}"))?;
        let side = self.side.as_ref().map(|side| side.to_ascii_lowercase());
        if let Some(side) = side.as_deref() {
            eyre::ensure!(
                matches!(side, "down" | "up" | "north" | "south" | "west" | "east"),
                "packet side must be down, up, north, south, west, or east"
            );
        }
        if let Some(session) = self.session_id.as_deref() {
            validate_packet_session_id(session)?;
        }

        let mut action = vec![
            "sfm:packet/send".to_owned(),
            self.dimension.clone(),
            self.x.to_string(),
            self.y.to_string(),
            self.z.to_string(),
        ];
        if let Some(side) = side {
            action.extend(["side".to_owned(), side]);
        }
        if let Some(session) = &self.session_id {
            action.extend(["session".to_owned(), session.clone()]);
        }
        action.push(self.value_json.clone());
        validate_action_tokens(&action)?;
        Ok(action)
    }

    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let action = self.action_tokens()?;
        invoke_packet_action(action, self.target, PACKET_SEND_SCHEMA, "send").await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_send_builds_exact_address_side_session_and_value_tokens() {
        let send = PacketSendArgs {
            dimension: "minecraft:overworld".to_owned(),
            x: 12,
            y: 64,
            z: -7,
            value_json: r#"{"message":"hello world"}"#.to_owned(),
            side: Some("NORTH".to_owned()),
            session_id: Some("123e4567-e89b-12d3-a456-426614174000".to_owned()),
            target: TargetArgs::default(),
        };
        assert_eq!(
            send.action_tokens().expect("packet send tokens"),
            [
                "sfm:packet/send",
                "minecraft:overworld",
                "12",
                "64",
                "-7",
                "side",
                "north",
                "session",
                "123e4567-e89b-12d3-a456-426614174000",
                r#"{"message":"hello world"}"#,
            ]
        );
    }

    #[test]
    fn packet_send_rejects_raw_bounded_json_that_overflows_after_escaping() {
        let send = PacketSendArgs {
            dimension: "minecraft:overworld".to_owned(),
            x: 0,
            y: 64,
            z: 0,
            value_json: format!("\"{}\"", "\\\"".repeat(1_023)),
            side: None,
            session_id: None,
            target: TargetArgs::default(),
        };
        let failure = send.action_tokens().expect_err("escaped value overflow");
        assert!(failure.to_string().contains("escaped action token"));
    }
}
