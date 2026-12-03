use crate::cli::InvocationHomes;
use crate::cli::jar::JarBuildOptionsArgs;
use crate::cli::run::RunClientPuppetArgs;
use crate::cli::run::RunGameTestServerArgs;
use facet::Facet;
use figue as args;
use sfm_build::jar_build::SourceCatalogAction;
use sfm_build::jar_build::SourceCatalogCategory;
use sfm_build::jar_build::SourceCatalogCommand;
use sfm_build::jar_build::SourceCatalogQuery;
use sfm_core::cancellation::CancellationToken;
use std::io;
use std::path::Path;

/// Discover and run SFM `GameTests`.
#[derive(Facet, Debug)]
pub struct GameTestArgs {
    /// `GameTest` subcommand.
    #[facet(args::subcommand)]
    pub command: GameTestCommand,
}

#[derive(Facet, Debug)]
#[repr(u8)]
pub enum GameTestCommand {
    /// Run SFM `GameTests` in an integrated client.
    RunClient(RunClientPuppetArgs),
    /// Run SFM `GameTests` in the dedicated game-test server.
    RunServer(RunGameTestServerArgs),
    /// List static SFM `GameTests` and dynamic generators.
    List(GameTestCatalogArgs),
    /// Show one static SFM `GameTest` or generator entry.
    Show(GameTestShowArgs),
}

#[derive(Facet, Debug)]
pub struct GameTestCatalogArgs {
    /// Projection selection to inspect.
    #[facet(flatten)]
    pub options: JarBuildOptionsArgs,
}

#[derive(Facet, Debug)]
pub struct GameTestShowArgs {
    /// Projection selection to inspect.
    #[facet(flatten)]
    pub options: JarBuildOptionsArgs,
    /// Canonical SFM test id or dynamic generator id.
    #[facet(args::positional)]
    pub id: String,
}

impl GameTestArgs {
    /// # Errors
    ///
    /// Returns an error if `GameTest` execution or static cataloguing fails.
    pub fn invoke(
        self,
        cancellation_token: CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<()> {
        let app_home = homes.app_home();
        match self.command {
            GameTestCommand::RunClient(args) => {
                args.invoke(cancellation_token, invocation_dir, homes)
            }
            GameTestCommand::RunServer(args) => {
                args.invoke(cancellation_token, invocation_dir, homes)
            }
            GameTestCommand::List(args) => SourceCatalogCommand::new(
                args.options.into_catalog_request(
                    SourceCatalogQuery {
                        category: SourceCatalogCategory::GameTest,
                        action: SourceCatalogAction::List,
                    },
                    app_home,
                    invocation_dir,
                )?,
                homes.build_context(),
                cancellation_token,
            )
            .invoke(&mut io::stdout()),
            GameTestCommand::Show(args) => SourceCatalogCommand::new(
                args.options.into_catalog_request(
                    SourceCatalogQuery {
                        category: SourceCatalogCategory::GameTest,
                        action: SourceCatalogAction::Show { id: args.id },
                    },
                    app_home,
                    invocation_dir,
                )?,
                homes.build_context(),
                cancellation_token,
            )
            .invoke(&mut io::stdout()),
        }
    }
}
