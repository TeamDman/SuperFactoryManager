use crate::cli::InvocationHomes;
use crate::cli::jar::JarBuildOptionsArgs;
use facet::Facet;
use sfm_build::jar_build::RunTestAction;
use sfm_build::jar_build::RunTestCommand as JarBuildRunTestCommand;
use sfm_build::jar_build::RunTestOptions;
use sfm_core::cancellation::CancellationToken;
use std::path::Path;

/// Arguments for compiling all Java source sets without launching userdev or tests.
#[derive(Facet, Debug, Clone)]
pub struct RunCompileArgs {
    /// Build and compile options.
    #[facet(flatten)]
    pub options: JarBuildOptionsArgs,
}

impl RunCompileArgs {
    /// # Errors
    ///
    /// Returns an error if planning, building, or Java compilation fails.
    pub fn invoke(
        self,
        cancellation_token: CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<()> {
        let app_home = homes.app_home();
        JarBuildRunTestCommand::new(
            self.options
                .into_project_request(app_home, invocation_dir)?,
            RunTestOptions {
                authority: None,
                executable: homes.executable().clone(),
                action: RunTestAction::Compile,
                filter: None,
                no_capture: false,
                icon_coverage: None,
            },
            homes.build_context(),
            cancellation_token,
        )
        .invoke()
    }
}
