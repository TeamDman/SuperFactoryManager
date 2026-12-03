#[cfg(any(windows, target_os = "linux"))]
use super::build_project_identity::BuildProjectIdentity;
#[cfg(any(windows, target_os = "linux"))]
use super::development_neoform_source::DevelopmentNeoformSource;
#[cfg(any(windows, target_os = "linux"))]
use super::development_neoform_source::development_neoform_source;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::engine::model::BuildPlan;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::nfrt_launch_contract::NfrtExportPlan;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::nfrt_requests::NfrtRequestCatalog;
#[cfg(any(windows, target_os = "linux"))]
use crate::jdk;
#[cfg(any(windows, target_os = "linux"))]
use crate::source_projection;
#[cfg(any(windows, target_os = "linux"))]
use std::sync::Arc;

#[cfg(any(windows, target_os = "linux"))]
pub(in crate::jar_build::engine) struct NeoformCompileSource<'a>(
    pub(in crate::jar_build::engine) DevelopmentNeoformSource<'a>,
);

#[cfg(any(windows, target_os = "linux"))]
impl<'a> NeoformCompileSource<'a> {
    pub(in crate::jar_build::engine) fn from_plan(plan: &'a BuildPlan) -> eyre::Result<Self> {
        match &plan.identity {
            BuildProjectIdentity::Catalog { project, target } => Ok(Self(
                development_neoform_source(project, &target.receipt.dependency_profile)?,
            )),
            BuildProjectIdentity::Worktree { .. } => {
                eyre::bail!("retained NeoForm host requires a checked catalog owner");
            }
        }
    }

    pub(in crate::jar_build::engine) fn owner(
        &self,
    ) -> &dyn source_projection::nfrt_project_owner::NfrtProjectOwner {
        &self.0.owner
    }

    pub(in crate::jar_build::engine) fn catalog(&self) -> NfrtRequestCatalog {
        NfrtRequestCatalog::new(Arc::clone(&self.0.dependencies))
    }

    pub(in crate::jar_build::engine) fn export(
        &self,
        selected: &jdk::ResolvedJava,
        executable: &[u8],
        invocation: &str,
    ) -> eyre::Result<NfrtExportPlan> {
        NfrtExportPlan::prepare_development(
            &self.0.owner,
            &self.0.dependencies,
            &self.0.supplement,
            selected,
            executable,
            invocation,
            false,
        )
    }
}
