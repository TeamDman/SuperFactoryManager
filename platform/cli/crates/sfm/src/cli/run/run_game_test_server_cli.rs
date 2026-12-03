use crate::cli::InvocationHomes;
use crate::cli::jar::JarBuildOptionsArgs;
use facet::Facet;
use figue as args;
use sfm_build::jar_build::GameTestBisectOptions;
use sfm_build::jar_build::GameTestServerOptions;
use sfm_build::jar_build::RunAction;
use sfm_build::jar_build::RunCommand;
use sfm_build::jar_build::RunRequest;
use sfm_core::cancellation::CancellationToken;
use std::path::Path;

/// Arguments for launching the Forge game test server userdev run config.
#[derive(Facet, Debug, Clone)]
pub struct RunGameTestServerArgs {
    /// Build and launch options.
    #[facet(flatten)]
    pub options: JarBuildOptionsArgs,

    /// Run only SFM game tests matching this selector. Supports unqualified names, `*`, `?`, and comma-separated selectors.
    #[facet(default, args::named)]
    pub filter: Option<String>,

    /// Optional game-test-server subcommand. Defaults to running the selected game tests.
    #[facet(default, args::subcommand)]
    pub command: Option<RunGameTestServerCliCommand>,
}

/// Game-test-server subcommands.
#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum RunGameTestServerCliCommand {
    /// Find a smaller set of other SFM game tests that makes the target fail.
    Bisect(RunGameTestBisectArgs),
}

/// Arguments for bisecting a target SFM game test against other game tests.
#[derive(Facet, Debug, Clone)]
pub struct RunGameTestBisectArgs {
    /// Target SFM game test that must be included in every run.
    #[facet(args::positional)]
    pub target: String,

    /// Stop after this many game-test-server launches.
    #[facet(default, args::named)]
    pub max_runs: Option<usize>,
}

impl RunGameTestServerArgs {
    /// # Errors
    ///
    /// Returns an error if planning, building, or launching fails.
    pub fn invoke(
        self,
        cancellation_token: CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<()> {
        let app_home = homes.app_home();
        let filter = self.filter.clone();
        let game_test_bisect = self.command.as_ref().map(|command| match command {
            RunGameTestServerCliCommand::Bisect(args) => GameTestBisectOptions {
                target: args.target.clone(),
                max_runs: args.max_runs,
            },
        });
        RunCommand::new(
            self.options
                .into_project_request(app_home, invocation_dir)?,
            RunRequest::new(RunAction::GameTestServer(GameTestServerOptions {
                game_test_filter: filter,
                game_test_bisect,
            })),
            homes.build_context(),
            cancellation_token,
        )
        .invoke()
    }
}
