use crate::cancellation::CancellationToken;
use crate::cli::InvocationHomes;
use crate::cli::jar::JarBuildOptionsArgs;
use crate::jar_build::BuildMode;
use crate::jar_build::RunTestAction;
use crate::jar_build::RunTestCommand as JarBuildRunTestCommand;
use crate::jar_build::RunTestOptions;
use facet::Facet;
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
                .into_options(BuildMode::Build, app_home, invocation_dir)?
                .with_environment(
                    homes.host(),
                    homes.java_trust(),
                    homes.available_cache_home(),
                ),
            RunTestOptions {
                authority: None,
                executable: homes.executable().clone(),
                action: RunTestAction::Compile,
                filter: None,
                no_capture: false,
                icon_coverage: None,
            },
            cancellation_token,
        )
        .invoke()
    }
}
