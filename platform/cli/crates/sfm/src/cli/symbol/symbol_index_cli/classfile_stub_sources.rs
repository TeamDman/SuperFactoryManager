use super::index_source_preflight::managed_source_roots;
use super::index_source_preflight::preflight_resolved_index_sources;
use super::resolved_index_context::ResolvedIndexContext;
use super::symbol_index_refresh_args::record_index_refresh_stage;
use sfm_build::dependency_classfile_stubs::MINECRAFT_CLASSFILE_STUB_PROVIDER_ID;
use sfm_build::dependency_classfile_stubs::materialize_locked_minecraft_classfile_stubs;
use sfm_build::dependency_inventory::SourceStatus;
use sfm_build::dependency_sources::SearchableSourceRoot;
use sfm_build::dependency_sources::SourcePreflight;
use sfm_build::dependency_sources::SourceProviderFilter;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::CacheHome;
use sfm_core::payload_fetcher::http_fetcher;
use std::path::PathBuf;
use std::time::Instant;

pub(super) fn materialize_classfile_stub_source(
    resolved: &ResolvedIndexContext,
    filter: &SourceProviderFilter,
    cancellation_token: &CancellationToken,
) -> eyre::Result<SourcePreflight> {
    let mut stage_started = Instant::now();
    let preflight = preflight_resolved_index_sources(resolved, filter)?;
    record_index_refresh_stage("initial_source_preflight", &mut stage_started);
    let classfile_stubs = materialize_locked_minecraft_classfile_stubs(
        &resolved.inventory,
        &resolved.minecraft_classfile_stub_source,
        &preflight,
        cancellation_token,
        &http_fetcher()?,
    )?;
    record_index_refresh_stage("materialize_or_reuse_stubs", &mut stage_started);
    tracing::info!(
        libraries = classfile_stubs.libraries,
        types = classfile_stubs.types,
        shadowed_types = classfile_stubs.shadowed_types,
        reused = classfile_stubs.reused,
        "materialized locked Minecraft classfile type stubs"
    );
    if reusable_managed_stub_preflight(
        &preflight,
        &resolved.inventory.cache_home,
        &resolved.minecraft_classfile_stub_source.target,
        classfile_stubs.reused,
    ) {
        // The initial pass already admitted these exact managed roots and the
        // stub materializer changed nothing. Retain the final preflight after
        // the index receipt/build: another tool-owned stub writer may replace
        // this version-scoped tree under a different shadow set meanwhile.
        record_index_refresh_stage("post_stub_source_preflight_reused", &mut stage_started);
        return Ok(preflight);
    }
    let current = preflight_resolved_index_sources(resolved, filter)?;
    record_index_refresh_stage("post_stub_source_preflight", &mut stage_started);
    Ok(current)
}

pub(super) fn reusable_managed_stub_preflight(
    preflight: &SourcePreflight,
    cache_home: &CacheHome,
    stub_target: &str,
    stubs_reused: bool,
) -> bool {
    stubs_reused
        && managed_source_roots(preflight, cache_home)
        // An unacquirable synthetic source can still appear in a separate
        // process. Only undeclared providers are permanently unavailable for
        // this frozen effective lock.
        && preflight.missing.iter().all(|missing| {
            !missing.acquirable
                && preflight.components.iter().any(|component| {
                    component.target == missing.target
                        && component.providers.is_empty()
                        && component.status == SourceStatus::NoneDeclared
                })
        })
        && preflight.roots.iter().any(|root| {
            root.identity == stub_target && root.provider_id == MINECRAFT_CLASSFILE_STUB_PROVIDER_ID
        })
}

pub(super) fn promote_materialized_classfile_stub_source(
    preflight: &mut SourcePreflight,
    target: &str,
    provider_id: &str,
    tree: PathBuf,
) -> eyre::Result<()> {
    let component = preflight
        .components
        .iter_mut()
        .find(|component| component.target == target)
        .ok_or_else(|| eyre::eyre!("materialized classfile stub target {target} is absent"))?;
    component.status = SourceStatus::Acquired;
    if let Some(provider) = component.preferred_provider.as_mut() {
        provider.status = SourceStatus::Acquired;
        provider.unavailable_reason = None;
    }
    for provider in &mut component.providers {
        provider.status = SourceStatus::Acquired;
        provider.unavailable_reason = None;
    }
    preflight.missing.retain(|missing| missing.target != target);
    preflight.roots.push(SearchableSourceRoot {
        identity: target.to_owned(),
        provider_id: provider_id.to_owned(),
        root: tree,
    });
    Ok(())
}
