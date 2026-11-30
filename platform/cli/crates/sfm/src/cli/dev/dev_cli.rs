use super::check::DevCheckArgs;
use crate::cancellation::CancellationToken;
use crate::cli::output::CliOutput;
use crate::paths::AppHome;
use facet::Facet;
use figue as args;
use std::path::Path;

#[derive(Debug, Facet)]
pub struct DevArgs {
    #[facet(args::subcommand)]
    pub command: DevCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum DevCommand {
    /// Check the Rust contributor toolchain, dependencies, formatting, lints, builds and tests.
    Check(DevCheckArgs),
}

impl DevArgs {
    pub(crate) fn invoke(
        self,
        invocation_dir: &Path,
        app_home: &AppHome,
        cancel: &CancellationToken,
    ) -> eyre::Result<CliOutput> {
        match self.command {
            DevCommand::Check(args) => args.invoke(invocation_dir, app_home, cancel),
        }
    }
}
