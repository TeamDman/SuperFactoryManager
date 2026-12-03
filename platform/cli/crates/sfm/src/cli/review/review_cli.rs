use super::ReviewSessionArgs;
use super::ReviewSessionCommand;
use super::ReviewSurfaceArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue::{self as args};
use sfm_core::cancellation::CancellationToken;
use std::path::Path;

#[derive(Facet, Debug)]
pub struct ReviewArgs {
    #[facet(args::subcommand)]
    pub command: ReviewCommand,
}

impl ReviewArgs {
    /// Invoke with cancellation propagated to filesystem capture.
    ///
    /// # Errors
    /// Reports ordinary review failures or cancellation before capture publication.
    pub fn invoke_with_cancellation(
        self,
        invocation_dir: &Path,
        cancellation: &CancellationToken,
    ) -> eyre::Result<CliOutput> {
        match self.command {
            ReviewCommand::Session(ReviewSessionArgs {
                command: ReviewSessionCommand::Create(args),
            }) => args.invoke_with_cancellation(invocation_dir, cancellation),
            command => command.invoke_in(invocation_dir),
        }
    }

    /// # Errors
    ///
    /// Returns an error when the selected review command cannot read, parse,
    /// validate, query, or summarize its review document.
    pub fn invoke_in(self, invocation_dir: &Path) -> eyre::Result<CliOutput> {
        self.command.invoke_in(invocation_dir)
    }
}

#[derive(Facet, Debug)]
#[repr(u8)]
pub enum ReviewCommand {
    /// Query or summarize a portable review-session document.
    Session(ReviewSessionArgs),
    /// Generate bounded, source-mapped review presentation surfaces.
    Surface(ReviewSurfaceArgs),
}

impl ReviewCommand {
    fn invoke_in(self, invocation_dir: &Path) -> eyre::Result<CliOutput> {
        match self {
            Self::Session(args) => args.invoke_in(invocation_dir),
            Self::Surface(args) => args.invoke_in(invocation_dir),
        }
    }
}
