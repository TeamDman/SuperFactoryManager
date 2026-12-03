use super::super::ResolvedSymbolQueryWorkspace;
use super::dependency_query_scan::catalog_project_has_dependency_index;
use super::index_commands::acquisition_commands;
use super::index_commands::render_refresh_command;
use super::index_source_preflight::preflight_resolved_index_sources;
use super::resolved_index_context::resolve_index_context_from_analysis;
use super::resolved_index_context::resolve_index_context_with_inventory;
use sfm_build::dependency_inventory::DependencyInventory;
use sfm_build::dependency_sources::SourcePreflight;
use sfm_build::dependency_sources::SourceProviderFilter;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::jar_build::engine::select_branch_source_cache_with_home;
use sfm_build::jar_build::engine::select_project_source_cache_with_home;
use sfm_core::artifact_lock::ArtifactLock;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_java_analysis::java_analysis::DEPENDENCY_JAVA_SYMBOL_INDEX_STREAM_SCHEMA;
use sfm_java_analysis::java_analysis::DefinitionDependencySourceRoot;
use sfm_java_analysis::java_analysis::DependencyJavaSymbolIndexBody;
use sfm_java_analysis::java_analysis::DependencyResolutionSelection;
use sfm_java_analysis::java_analysis::DependencySymbolIndexCompleteness;
use sfm_java_analysis::java_analysis::DependencySymbolIndexQueryOutput;
use sfm_java_analysis::java_analysis::JavaClasspathMode;
use sfm_java_analysis::java_analysis::SymbolQueryCompleteness;
use sfm_java_analysis::java_analysis::scan_dependency_java_symbol_index;
use std::fs::canonicalize;

/// Load the immutable dependency declarations needed by a correctness-first
/// direct definition-at-position query. The later supervised provider can
/// retain this body instead of rescanning it for each request.
pub(in crate::cli::symbol) fn load_definition_at_position_dependencies(
    host: &MinecraftToolchainEnvironment,
    selection: &ResolvedSymbolQueryWorkspace,
    cancellation_token: &CancellationToken,
    app_home: &AppHome,
) -> eyre::Result<(
    Option<DependencyJavaSymbolIndexBody>,
    Option<DependencySymbolIndexQueryOutput>,
    Vec<DefinitionDependencySourceRoot>,
)> {
    let workspace = &selection.workspace;
    let branch = &selection.branch;
    let project_root = selection.project_root.as_deref();
    let cache_root = selection.cache_root.as_deref();
    let cache_home = selection.cache_home.as_ref();
    if workspace.context.classpath_mode == JavaClasspathMode::Isolated
        && !catalog_project_has_dependency_index(project_root)?
    {
        return Ok((None, None, Vec::new()));
    }

    let selected = if let Some(project_root) = project_root {
        select_project_source_cache_with_home(
            project_root,
            cache_root,
            cache_home,
            cancellation_token,
        )?
    } else {
        select_branch_source_cache_with_home(
            branch,
            cache_root,
            cache_home,
            cancellation_token,
            app_home,
        )?
    };
    let resolved = if let Some(project_root) = project_root {
        resolve_index_context_with_inventory(
            host,
            DependencyInventory::load_project(project_root, selected.home().clone())?,
            &workspace.context,
            selected.home().clone(),
        )?
    } else {
        resolve_index_context_from_analysis(
            host,
            branch,
            &workspace.context,
            selected.home().clone(),
            app_home,
        )?
    };
    let _live_query_lock = ArtifactLock::acquire_with_cancellation(
        resolved.store.live_query_lock_path(),
        "direct definition-at-position query",
        cancellation_token.clone(),
    )?;
    let probe = resolved.store.probe(&resolved.identity)?;
    let preflight = preflight_resolved_index_sources(&resolved, &SourceProviderFilter::default())?;
    let loaded = if probe.loadable {
        let (manifest, payload_path) = resolved.store.validated_payload(
            &resolved.identity,
            DEPENDENCY_JAVA_SYMBOL_INDEX_STREAM_SCHEMA,
        )?;
        let scan = scan_dependency_java_symbol_index(
            &payload_path,
            &resolved.identity,
            &manifest.counts,
            DependencyResolutionSelection::None,
            |_, _, _, _, _| true,
            |_, _, _, _, _| false,
        )?;
        Some((manifest, scan.body))
    } else {
        None
    };
    let completeness = loaded.as_ref().map_or(
        SymbolQueryCompleteness::Incomplete,
        |(manifest, _)| match manifest.completeness {
            DependencySymbolIndexCompleteness::Complete => SymbolQueryCompleteness::Complete,
            DependencySymbolIndexCompleteness::Partial => SymbolQueryCompleteness::Incomplete,
        },
    );
    let evidence = DependencySymbolIndexQueryOutput {
        status: probe.status,
        completeness,
        expected_identity: resolved.identity.digest,
        portable_path: probe.layout.portable.root,
        path: probe.layout.concrete.root.display().to_string(),
        reason: probe.reason,
        refresh_command: render_refresh_command(branch, project_root, cache_root)?,
        acquisition_commands: acquisition_commands(&preflight, branch, project_root, cache_root)?,
    };
    let source_roots = definition_dependency_source_roots(&preflight)?;
    Ok((loaded.map(|(_, body)| body), Some(evidence), source_roots))
}

fn definition_dependency_source_roots(
    preflight: &SourcePreflight,
) -> eyre::Result<Vec<DefinitionDependencySourceRoot>> {
    let mut projected = preflight
        .roots
        .iter()
        .map(|root| {
            Ok((
                format!("dependency/{}/{}", root.identity, root.provider_id),
                format!("dependency:{}", root.identity.replace('/', ":")),
                canonicalize(&root.root)?,
            ))
        })
        .collect::<eyre::Result<Vec<_>>>()?;
    projected.sort();
    projected.dedup();
    Ok(projected
        .into_iter()
        .enumerate()
        .map(
            |(index, (report_prefix, source_set, canonical_absolute_path))| {
                DefinitionDependencySourceRoot {
                    root_id: format!("dependency-source-{index}"),
                    report_prefix,
                    source_set,
                    canonical_absolute_path,
                }
            },
        )
        .collect())
}
