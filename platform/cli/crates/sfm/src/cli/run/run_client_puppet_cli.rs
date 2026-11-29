use crate::cancellation::CancellationToken;
use crate::cli::InvocationHomes;
use crate::cli::jar::JarBuildOptionsArgs;
use crate::jar_build::BuildMode;
use crate::jar_build::BuildOptions;
use crate::jar_build::ClientPuppetKeepOpen;
use crate::jar_build::RunCommand;
use crate::jar_build::RunKind;
use crate::jar_build::RunOptions;
use crate::paths::AppHome;
use crate::paths::InvocationDirectory;
use facet::Facet;
use figue as args;
use std::path::Path;
use std::path::PathBuf;

/// Arguments for launching the Forge client and running SFM game tests.
#[derive(Facet, Debug, Clone)]
pub struct RunClientPuppetArgs {
    /// Build and launch options.
    #[facet(flatten)]
    pub options: JarBuildOptionsArgs,

    /// SFM checkout containing platform/cli to build with its existing lockfile; defaults to the launched checkout.
    #[facet(default, args::named)]
    pub control_cli_source_root: Option<PathBuf>,

    /// Run only SFM game tests matching this selector. Supports unqualified names, `*`, `?`, and comma-separated selectors.
    #[facet(default, args::named)]
    pub filter: Option<String>,

    /// Keep the client open after tests pass. Bare `--keep-open` keeps it open forever; a value accepts humantime durations like `30s` or `5m`.
    #[facet(default, args::named)]
    pub keep_open: Option<Option<String>>,
}

impl RunClientPuppetArgs {
    pub(crate) fn into_options(
        self,
        mode: BuildMode,
        app_home: &AppHome,
        invocation_dir: &Path,
    ) -> eyre::Result<BuildOptions> {
        self.options.into_options(mode, app_home, invocation_dir)
    }

    /// # Errors
    ///
    /// Returns an error if planning, building, launching, or game-test validation fails.
    pub fn invoke(
        self,
        cancellation_token: CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<()> {
        let app_home = homes.app_home();
        let filter = self.filter.clone();
        let directory = InvocationDirectory::new(invocation_dir)?;
        let control_cli_source_root = self
            .control_cli_source_root
            .as_deref()
            .map(|path| directory.resolve(path))
            .transpose()?;
        let client_puppet_keep_open = ClientPuppetKeepOpen::from_cli(self.keep_open.clone())?;
        RunCommand::with_run_options(
            self.into_options(BuildMode::Build, app_home, invocation_dir)?
                .with_environment(
                    homes.host(),
                    homes.java_trust(),
                    homes.available_cache_home(),
                ),
            RunKind::ClientPuppet,
            RunOptions {
                control_cli_source_root,
                game_test_filter: filter,
                game_test_bisect: None,
                client_puppet_keep_open,
                ..RunOptions::default()
            },
            cancellation_token,
        )
        .invoke()
    }
}
