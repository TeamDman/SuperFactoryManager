use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_container::container_build::prebuilt_runtime::pack;
use sfm_core::cancellation::CancellationToken;
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct ContainerPackRuntimeArgs {
    /// Named projection prepared by the offline `GameTest` preview dry-run.
    #[facet(args::positional)]
    pub projection: String,
    /// Work area of the Linux image preparation stage. Defaults to /work.
    #[facet(default, args::named)]
    pub work_dir: Option<PathBuf>,
}

impl ContainerPackRuntimeArgs {
    pub(super) fn pack_root(&self, invocation: &Path) -> PathBuf {
        self.work_dir
            .as_ref()
            .map_or_else(|| PathBuf::from("/work"), |p| invocation.join(p))
    }

    pub(in crate::cli::container) fn invoke(
        self,
        invocation: &Path,
        homes: &InvocationHomes,
        cancel: &CancellationToken,
    ) -> eyre::Result<CliOutput> {
        Ok(CliOutput::facet(pack(
            &self.pack_root(invocation),
            &self.projection,
            &homes.host().executable_search_dirs,
            cancel,
        )?))
    }
}
