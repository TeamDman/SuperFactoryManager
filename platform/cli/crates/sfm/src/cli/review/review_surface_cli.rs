use super::ReviewSurfaceGenerateArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue::{self as args};
use std::path::Path;

#[derive(Facet, Debug)]
pub struct ReviewSurfaceArgs {
    #[facet(args::subcommand)]
    pub command: ReviewSurfaceCommand,
}

impl ReviewSurfaceArgs {
    pub(super) fn invoke_in(self, invocation_dir: &Path) -> eyre::Result<CliOutput> {
        match self.command {
            ReviewSurfaceCommand::Generate(args) => args.invoke_in(invocation_dir),
        }
    }
}

#[derive(Facet, Debug)]
#[repr(u8)]
pub enum ReviewSurfaceCommand {
    /// Generate one deterministic text or Java-structured diff from an exact request JSON file.
    Generate(ReviewSurfaceGenerateArgs),
}
