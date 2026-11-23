use crate::cancellation::CancellationToken;
use crate::cli::InvocationHomes;
use crate::cli::jar::JarBuildOptionsArgs;
use crate::cli::output::CliOutput;
use crate::cli::run::RunTestArgs;
use crate::cli::test_preflight_args::TestPreflightArgs;
use crate::jar_build::BuildMode;
use crate::jar_build::SourceCatalogAction;
use crate::jar_build::SourceCatalogCategory;
use crate::jar_build::SourceCatalogCommand;
use crate::jar_build::SourceCatalogQuery;
use facet::Facet;
use figue as args;
use std::path::Path;

/// Discover and run Java `JUnit` tests.
#[derive(Facet, Debug)]
pub struct TestArgs {
    /// Test subcommand.
    #[facet(args::subcommand)]
    pub command: TestCommand,
}

#[derive(Facet, Debug)]
#[repr(u8)]
pub enum TestCommand {
    /// Verify all ten approved `JUnit` dependency closures before any build or Java.
    Preflight(TestPreflightArgs),
    /// Compile and run Java `JUnit` tests.
    Run(RunTestArgs),
    /// List statically discovered Java `JUnit` methods.
    List(TestCatalogArgs),
    /// Show one statically discovered Java `JUnit` method.
    Show(TestShowArgs),
}

#[derive(Facet, Debug)]
pub struct TestCatalogArgs {
    /// Projection selection to inspect.
    #[facet(flatten)]
    pub options: JarBuildOptionsArgs,
}

#[derive(Facet, Debug)]
pub struct TestShowArgs {
    /// Projection selection to inspect.
    #[facet(flatten)]
    pub options: JarBuildOptionsArgs,
    /// Canonical `package.Class#method` test id.
    #[facet(args::positional)]
    pub id: String,
}

impl TestArgs {
    /// # Errors
    ///
    /// Returns an error if test execution or static cataloguing fails.
    pub fn invoke(
        self,
        cancellation_token: CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<CliOutput> {
        if let TestCommand::Preflight(args) = self.command {
            return args.invoke(&cancellation_token, invocation_dir, homes.cache_home()?);
        }
        let app_home = homes.app_home();
        match self.command {
            TestCommand::Preflight(_) => unreachable!("handled above"),
            TestCommand::Run(args) => args.invoke(cancellation_token, invocation_dir, homes),
            TestCommand::List(args) => SourceCatalogCommand::new(
                args.options
                    .into_options(BuildMode::Plan, app_home, invocation_dir)?
                    .with_cache_home(homes.available_cache_home()),
                SourceCatalogQuery {
                    category: SourceCatalogCategory::Test,
                    action: SourceCatalogAction::List,
                },
                cancellation_token,
            )
            .invoke(),
            TestCommand::Show(args) => SourceCatalogCommand::new(
                args.options
                    .into_options(BuildMode::Plan, app_home, invocation_dir)?
                    .with_cache_home(homes.available_cache_home()),
                SourceCatalogQuery {
                    category: SourceCatalogCategory::Test,
                    action: SourceCatalogAction::Show { id: args.id },
                },
                cancellation_token,
            )
            .invoke(),
        }?;
        Ok(CliOutput::none())
    }
}
