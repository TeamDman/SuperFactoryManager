use crate::cancellation::CancellationToken;
use crate::cli::output::CliOutput;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::issue610;
use facet::Facet;
use figue as args;
use std::path::Path;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct Issue610ProjectionsArgs {
    /// Checkout containing the synchronized portable and plain release projections.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
}

impl Issue610ProjectionsArgs {
    pub(in crate::cli::test) fn invoke(
        self,
        invocation_dir: &Path,
        token: &CancellationToken,
    ) -> eyre::Result<CliOutput> {
        let catalog = CoreCatalog::load_for_invocation(self.repo_root.as_deref(), invocation_dir)?;
        Ok(CliOutput::facet(issue610::check(&catalog, token)?))
    }
}
