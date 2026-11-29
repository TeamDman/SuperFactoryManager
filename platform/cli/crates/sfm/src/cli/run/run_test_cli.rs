use crate::cancellation::CancellationToken;
use crate::cli::InvocationHomes;
use crate::cli::jar::JarBuildOptionsArgs;
use crate::jar_build::BuildMode;
use crate::jar_build::BuildSelection;
use crate::jar_build::RunTestAction;
use crate::jar_build::RunTestCommand as JarBuildRunTestCommand;
use crate::jar_build::RunTestOptions;
use facet::Facet;
use figue as args;
use std::path::Path;

/// Arguments for compiling and running the Java `JUnit` test source set.
#[derive(Facet, Debug, Clone)]
pub struct RunTestArgs {
    /// Build and test options.
    #[facet(flatten)]
    pub options: JarBuildOptionsArgs,

    /// Show captured stdout/stderr from successful tests.
    #[facet(default = false, args::named)]
    pub no_capture: bool,

    /// Run or list only tests whose display name, class, method, or unique id contains this text.
    #[facet(default, args::named)]
    pub filter: Option<String>,

    /// Audit `ItemStack` icon coverage in this checkout and save the named report.
    #[facet(default, args::named)]
    pub icon_coverage_run: Option<String>,

    /// Optional test subcommand. Defaults to running tests.
    #[facet(default, args::subcommand)]
    pub command: Option<RunTestCliCommand>,
}

/// Java `JUnit` test subcommands.
#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum RunTestCliCommand {
    /// List discovered Java `JUnit` tests without running them.
    List(RunTestListArgs),
}

/// Arguments for listing Java `JUnit` tests.
#[derive(Facet, Debug, Clone, Default)]
pub struct RunTestListArgs;

impl RunTestCliCommand {
    const fn action(&self) -> RunTestAction {
        match self {
            RunTestCliCommand::List(_) => RunTestAction::List,
        }
    }
}

impl RunTestArgs {
    /// # Errors
    ///
    /// Returns an error if planning, building, compiling tests, or running `JUnit` fails.
    pub fn invoke(
        self,
        cancellation_token: CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<()> {
        let app_home = homes.app_home();
        let Self {
            options,
            no_capture,
            mut filter,
            command,
            icon_coverage_run,
        } = self;
        let action = command
            .as_ref()
            .map_or(RunTestAction::Run, RunTestCliCommand::action);
        let options = options
            .into_options(BuildMode::Build, app_home, invocation_dir)?
            .with_environment(
                homes.host(),
                homes.java_trust(),
                homes.available_cache_home(),
            );
        let icon_coverage = if let Some(label) = icon_coverage_run {
            eyre::ensure!(
                command.is_none() && filter.is_none(),
                "--icon-coverage-run selects its own JUnit test"
            );
            eyre::ensure!(
                !label.is_empty()
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')),
                "invalid report label"
            );
            let BuildSelection::Projection {
                repo_root,
                projections,
            } = &options.selection
            else {
                eyre::bail!("icon coverage requires a catalog projection");
            };
            eyre::ensure!(
                projections.len() == 1,
                "icon coverage requires one projection"
            );
            filter = Some("SFMItemstackPreviewCoverageTests".into());
            Some((repo_root.to_path_buf(), label))
        } else {
            None
        };
        JarBuildRunTestCommand::new(
            options,
            RunTestOptions {
                authority: None,
                executable: homes.executable().clone(),
                action,
                filter,
                no_capture,
                icon_coverage,
            },
            cancellation_token,
        )
        .invoke()
    }
}
