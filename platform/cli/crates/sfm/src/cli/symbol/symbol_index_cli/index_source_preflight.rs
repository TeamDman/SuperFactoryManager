use super::classfile_stub_sources::promote_materialized_classfile_stub_source;
use super::resolved_index_context::ResolvedIndexContext;
use sfm_build::dependency_classfile_stubs::materialized_classfile_stub_tree_matches;
use sfm_build::dependency_inventory::DependencyInventory;
use sfm_build::dependency_locked_sources::LockedArtifactSource;
use sfm_build::dependency_locked_sources::append_locked_artifact_source_preflight;
use sfm_build::dependency_sources::SourcePreflight;
use sfm_build::dependency_sources::SourceProviderFilter;
use sfm_build::dependency_sources::SourceProviderSelection;
use sfm_build::dependency_sources::preflight_sources;
use sfm_core::paths::CacheHome;
use sfm_lockfile::toolchain_lockfile_schema::version::v3::DependencyKindV3;
use sfm_lockfile::toolchain_lockfile_schema::version::v3::DependencyRoleV3;
use std::path::Component;

fn preflight_index_sources(
    inventory: &DependencyInventory,
    locked_artifact_sources: &[LockedArtifactSource],
    filter: &SourceProviderFilter,
) -> eyre::Result<SourcePreflight> {
    let dependencies = inventory
        .dependencies()
        .filter(|dependency| {
            dependency.kind != DependencyKindV3::Tool && dependency.role != DependencyRoleV3::Build
        })
        .map(|dependency| dependency.id.clone())
        .collect::<Vec<_>>();
    let mut preflight = preflight_sources(
        inventory,
        &dependencies,
        filter,
        SourceProviderSelection::PreferredMatching,
    )?;
    append_locked_artifact_source_preflight(inventory, locked_artifact_sources, &mut preflight)?;
    Ok(preflight)
}

pub(super) fn preflight_resolved_index_sources(
    resolved: &ResolvedIndexContext,
    filter: &SourceProviderFilter,
) -> eyre::Result<SourcePreflight> {
    let mut preflight = preflight_index_sources(
        &resolved.inventory,
        &resolved.locked_artifact_sources,
        filter,
    )?;
    let source = &resolved.minecraft_classfile_stub_source;
    if materialized_classfile_stub_tree_matches(&resolved.inventory, source, &preflight)? {
        let tree = resolved
            .inventory
            .local_path(&source.provider.derived_checks.tree_cache_path)?;
        promote_materialized_classfile_stub_source(
            &mut preflight,
            &source.target,
            &source.provider.id,
            tree,
        )?;
    }
    Ok(preflight)
}

// Private or editable roots retain exhaustive refresh. A matching receipt
// alone is only sufficient for tool-owned source trees under the selected cache.
pub(super) fn managed_source_roots(preflight: &SourcePreflight, cache_home: &CacheHome) -> bool {
    preflight.roots.iter().all(|root| {
        root.root.is_absolute()
            && root.root.starts_with(&cache_home.0)
            && !root
                .root
                .components()
                .any(|component| matches!(component, Component::ParentDir))
    })
}
