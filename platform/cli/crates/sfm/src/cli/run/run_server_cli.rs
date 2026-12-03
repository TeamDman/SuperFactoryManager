use crate::cli::InvocationHomes;
use crate::cli::jar::JarBuildOptionsArgs;
use facet::Facet;
use figue as args;
use sfm_build::jar_build::RunAction;
use sfm_build::jar_build::RunCommand;
use sfm_build::jar_build::RunRequest;
use sfm_build::jar_build::RuntimeLaunchOptions;
use sfm_core::cancellation::CancellationToken;
use std::path::Path;

/// Arguments for launching the Forge server userdev run config.
#[derive(Facet, Debug, Clone)]
pub struct RunServerArgs {
    /// Build and launch options.
    #[facet(flatten)]
    pub options: JarBuildOptionsArgs,
    /// Persistent runtime slot; defaults to the lowest free positive slot.
    #[facet(default, args::named)]
    pub runtime_slot: Option<u32>,
    /// Share the explicit runtime slot, retaining Minecraft's native world lock.
    #[facet(default, args::named)]
    pub share_runtime: bool,
}

impl RunServerArgs {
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
        eyre::ensure!(
            !self.share_runtime || self.runtime_slot.is_some(),
            "--share-runtime requires explicit --runtime-slot"
        );
        let run_options = RuntimeLaunchOptions {
            runtime_slot: self.runtime_slot,
            share_runtime: self.share_runtime,
            ..RuntimeLaunchOptions::default()
        };
        RunCommand::new(
            self.options
                .into_project_request(app_home, invocation_dir)?,
            RunRequest {
                action: RunAction::Server,
                launch: run_options,
            },
            homes.build_context(),
            cancellation_token,
        )
        .invoke()
    }
}
