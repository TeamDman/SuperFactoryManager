use crate::cli::control::TargetArgs;
use crate::cli::control::structured_action::packet_output;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::packet::PacketListRequest;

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
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let report = PacketListRequest {
            after_sequence: self.after_sequence,
            limit: self.limit,
            session_id: self.session_id,
            target: self.target.into(),
        }
        .execute()
        .await?;
        packet_output(report.payload, "list", &report.status)
    }
}
