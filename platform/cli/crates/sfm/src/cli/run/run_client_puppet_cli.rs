use crate::cli::InvocationHomes;
use crate::cli::jar::JarBuildOptionsArgs;
use facet::Facet;
use figue as args;
use sfm_build::jar_build::ClientPuppetKeepOpen;
use sfm_build::jar_build::ClientPuppetOptions;
use sfm_build::jar_build::RunAction;
use sfm_build::jar_build::RunCommand;
use sfm_build::jar_build::RunRequest;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::InvocationDirectory;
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
        RunCommand::new(
            self.options
                .into_project_request(app_home, invocation_dir)?,
            RunRequest::new(RunAction::ClientPuppet(ClientPuppetOptions {
                control_cli_source_root,
                game_test_filter: filter,
                client_puppet_keep_open,
            })),
            homes.build_context(),
            cancellation_token,
        )
        .invoke()
    }
}
