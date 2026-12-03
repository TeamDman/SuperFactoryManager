use crate::cli::control::TargetArgs;
use crate::cli::control::structured_action::packet_output;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::packet::PacketSendRequest;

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
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let report = PacketSendRequest {
            dimension: self.dimension,
            x: self.x,
            y: self.y,
            z: self.z,
            value_json: self.value_json,
            side: self.side,
            session_id: self.session_id,
            target: self.target.into(),
        }
        .execute()
        .await?;
        packet_output(report.payload, "send", &report.status)
    }
}
