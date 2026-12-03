#[cfg(any(windows, target_os = "linux"))]
use crate::source_projection;
#[cfg(any(windows, target_os = "linux"))]
use crate::source_projection::catalog_owned_project::CatalogOwnedProject;
#[cfg(any(windows, target_os = "linux"))]
use std::sync::Arc;

// Exact NeoForm compile admission and
// acquisition; no inherited launcher outputs or arbitrary byte-batch inputs.

#[cfg(any(windows, target_os = "linux"))]
pub(in crate::jar_build::engine) struct DevelopmentNeoformSource<'a> {
    pub(in crate::jar_build::engine) owner:
        source_projection::nfrt_project_owner::DevelopmentNfrtSourceOwner<'a>,
    pub(in crate::jar_build::engine) dependencies:
        Arc<source_projection::development_nfrt_dependencies::DevelopmentNfrtDependencies>,
    pub(in crate::jar_build::engine) supplement:
        source_projection::nfrt_child_identity_supplement::NfrtChildIdentitySupplement,
}

#[cfg(any(windows, target_os = "linux"))]
pub(in crate::jar_build::engine) fn development_neoform_source<'a>(
    project: &'a CatalogOwnedProject,
    profile: &str,
) -> eyre::Result<DevelopmentNeoformSource<'a>> {
    let owner =
        crate::source_projection::nfrt_project_owner::DevelopmentNfrtSourceOwner::from_checked(
            project, profile,
        )?;
    let dependencies = Arc::new(source_projection::development_nfrt_dependencies::DevelopmentNfrtDependencies::from_checked(&owner, false)?);
    let supplement = source_projection::nfrt_child_identity_supplement::NfrtChildIdentitySupplement::from_development(Arc::clone(&dependencies), false)?;
    Ok(DevelopmentNeoformSource {
        owner,
        dependencies,
        supplement,
    })
}
