use crate::cli::InvocationHomes;
use crate::cli::jar::JarBuildOptionsArgs;
use facet::Facet;
use figue as args;
use sfm_build::jar_build::RunAction;
use sfm_build::jar_build::RunCommand;
use sfm_build::jar_build::RunRequest;
use sfm_core::cancellation::CancellationToken;
use std::path::Path;

/// Arguments for launching the Forge client and exiting when the title screen opens.
#[derive(Facet, Debug, Clone)]
pub struct RunClientSmokeArgs {
    /// Build and launch options.
    #[facet(flatten)]
    pub options: JarBuildOptionsArgs,

    /// Launch SFM without dependency mod jars declared by the schema v3 lockfile.
    #[facet(default, args::named)]
    pub solo: bool,
}

impl RunClientSmokeArgs {
    /// # Errors
    ///
    /// Returns an error if planning, building, launching, or title-screen detection fails.
    pub fn invoke(
        self,
        cancellation_token: CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<()> {
        let app_home = homes.app_home();
        let solo = self.solo;
        RunCommand::new(
            self.options
                .into_project_request(app_home, invocation_dir)?,
            RunRequest::new(RunAction::ClientSmoke { solo }),
            homes.build_context(),
            cancellation_token,
        )
        .invoke()
    }
}
