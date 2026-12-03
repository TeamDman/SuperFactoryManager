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

/// Arguments for resolving the clean-slate jar build graph.
#[derive(Facet, Debug, Clone)]
pub struct JarPlanArgs {
    /// Jar build planning options.
    #[facet(flatten)]
    pub options: JarBuildOptionsArgs,

    /// Plan a create-only .jar filename in one projection's existing build/libs directory; existing outputs are refused.
    #[facet(default, args::named)]
    pub output_name: Option<String>,
}

impl JarPlanArgs {
    pub(crate) fn into_request(
        self,
        app_home: &AppHome,
        invocation_dir: &Path,
    ) -> eyre::Result<BuildRequest> {
        Ok(BuildRequest {
            project: self
                .options
                .into_project_request(app_home, invocation_dir)?,
            mode: BuildMode::Plan,
            output_name: self.output_name,
        })
    }

    /// # Errors
    ///
    /// Returns an error if the clean-slate plan cannot be resolved or written.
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
