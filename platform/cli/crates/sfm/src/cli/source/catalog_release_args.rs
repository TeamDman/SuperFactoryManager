use super::catalog_release_command::CatalogReleaseCommand;
use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
use eyre::Result;
use facet::Facet;
use figue as args;
use sfm_core::cancellation::CancellationToken;
use std::path::Path;

#[derive(Debug, Facet)]
pub struct CatalogReleaseArgs {
    #[facet(args::subcommand)]
    pub command: CatalogReleaseCommand,
}

impl CatalogReleaseArgs {
    pub(super) fn invoke_in(
        self,
        cancellation: &CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> Result<CliOutput> {
        match self.command {
            CatalogReleaseCommand::JarDistance(args) => args.invoke(invocation_dir, cancellation),
            CatalogReleaseCommand::Plan(args) => args.invoke(invocation_dir, cancellation),
            CatalogReleaseCommand::Prepare(args) => args.invoke(invocation_dir, cancellation),
            CatalogReleaseCommand::Publish(args) => {
                args.invoke(invocation_dir, cancellation, homes)
            }
        }
    }
}
