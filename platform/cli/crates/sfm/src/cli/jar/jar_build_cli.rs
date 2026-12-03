use super::JarBuildOptionsArgs;
use crate::cli::InvocationHomes;
use facet::Facet;
use figue as args;
use sfm_build::jar_build::BuildCommand;
use sfm_build::jar_build::BuildMode;
use sfm_build::jar_build::BuildRequest;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use std::path::Path;

/// Arguments for building an SFM mod jar without invoking Gradle.
#[derive(Facet, Debug, Clone)]
pub struct JarBuildArgs {
    /// Jar build options.
    #[facet(flatten)]
    pub options: JarBuildOptionsArgs,

    /// Create-only .jar filename in one projection's existing build/libs directory; existing outputs are refused.
    #[facet(default, args::named)]
    pub output_name: Option<String>,
}

impl JarBuildArgs {
    pub(crate) fn into_request(
        self,
        app_home: &AppHome,
        invocation_dir: &Path,
    ) -> eyre::Result<BuildRequest> {
        Ok(BuildRequest {
            project: self
                .options
                .into_project_request(app_home, invocation_dir)?,
            mode: BuildMode::Build,
            output_name: self.output_name,
        })
    }

    /// # Errors
    ///
    /// Returns an error if planning fails or an unsupported build node is reached.
    pub fn invoke(
        self,
        cancellation_token: CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<()> {
        let request = self.into_request(homes.app_home(), invocation_dir)?;
        BuildCommand::new(request, homes.build_context(), cancellation_token).invoke()
    }
}
