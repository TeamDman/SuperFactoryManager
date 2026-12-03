use crate::cli::control::TargetArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::invoke::InvokeRequest;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct InvokeArgs {
    /// Read descriptors from this directory. Defaults to the local SFM instance directory.
    #[facet(default, args::named)]
    pub descriptor_dir: Option<PathBuf>,
    /// Registered SFM client action id followed by its action arguments.
    #[facet(args::positional)]
    pub action: Vec<String>,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl InvokeArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let report = InvokeRequest {
            descriptor_dir: self.descriptor_dir,
            action: self.action,
            target: self.target.into(),
        }
        .execute()
        .await?;
        Ok(CliOutput::facet(report))
    }
}
