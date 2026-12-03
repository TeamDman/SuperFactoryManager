use crate::cli::control::TargetArgs;
use crate::cli::control::structured_action::structured_output;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::manager::ManagerShowRequest;

#[derive(Debug, Facet)]
pub struct ManagerShowArgs {
    /// Exact dimension resource location, such as minecraft:overworld.
    #[facet(args::positional)]
    pub dimension: String,
    #[facet(args::positional)]
    pub x: i32,
    #[facet(args::positional)]
    pub y: i32,
    #[facet(args::positional)]
    pub z: i32,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ManagerShowArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let report = ManagerShowRequest {
            dimension: self.dimension,
            x: self.x,
            y: self.y,
            z: self.z,
            target: self.target.into(),
        }
        .execute()
        .await?;
        structured_output(report, "manager show")
    }
}
