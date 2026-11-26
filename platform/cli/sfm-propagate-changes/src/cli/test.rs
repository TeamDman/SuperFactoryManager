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

mod action_services;
mod issue610_controls;
mod issue610_projections;
mod issue610_rounding;
mod java_fixture;
mod recipe_namespaces;
mod vox_control;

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
    /// Check the recipe and advancement migration against the preceding release on every target.
    RecipeNamespaces(recipe_namespaces::RecipeNamespacesArgs),
    /// Check projected action-service membership and exercise its headless Java policy contract.
    ActionServices(action_services::ActionServicesArgs),
    /// Exercise the generated Issue 610 scheduler with a JDK and no Minecraft process.
    Issue610Controls(issue610_controls::Issue610ControlsArgs),
    /// Compare the portable Issue 610 fixtures with their generated release counterparts.
    Issue610Projections(issue610_projections::Issue610ProjectionsArgs),
    /// Exercise the actual Mekanism energy adapter with its resolved 1.21.1 classpath.
    Issue610Rounding(issue610_rounding::Issue610RoundingArgs),
    /// Exercise the generated Java control service against the Rust sfm client over loopback.
    VoxControl(vox_control::VoxControlArgs),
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
            TestCommand::ActionServices(args) => {
                return args.invoke(invocation_dir, &cancellation_token);
            }
            TestCommand::Issue610Controls(args) => {
                return args.invoke(invocation_dir, &cancellation_token);
            }
            TestCommand::Issue610Projections(args) => {
                return args.invoke(invocation_dir, &cancellation_token);
            }
            TestCommand::Issue610Rounding(args) => {
                return args.invoke(invocation_dir, &cancellation_token);
            }
            TestCommand::VoxControl(args) => {
                return args.invoke(invocation_dir, &cancellation_token);
            }
            TestCommand::RecipeNamespaces(args) => {
                return args.invoke(invocation_dir, &cancellation_token);
            }
            TestCommand::Preflight(_) => unreachable!("handled above"),
            TestCommand::Run(args) => args.invoke(cancellation_token, invocation_dir, homes),
            TestCommand::List(args) => SourceCatalogCommand::new(
                args.options
                    .into_options(BuildMode::Plan, app_home, invocation_dir)?
                    .with_invocation(homes),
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
                    .with_invocation(homes),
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
