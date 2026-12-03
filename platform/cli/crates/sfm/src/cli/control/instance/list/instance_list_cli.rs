use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::instance::InstanceListRequest;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct InstanceListArgs {
    /// Read descriptors from this directory. Defaults to the local SFM instance directory.
    #[facet(default, args::named)]
    pub descriptor_dir: Option<PathBuf>,
}

impl InstanceListArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let report = InstanceListRequest {
            descriptor_dir: self.descriptor_dir,
        }
        .execute()
        .await?;
        Ok(CliOutput::facet(report))
    }
}
