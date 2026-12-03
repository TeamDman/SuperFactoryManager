use super::super::ResolvedSymbolQueryWorkspace;
use super::super::SymbolQueryIndex;
use super::DependencySymbolQuery;
use super::dependency_query_scan::catalog_project_has_dependency_index;
use super::dependency_query_scan::load_dependency_query_scan;
use super::dependency_query_scan::workspace_resolution_vocabulary;
use super::index_commands::acquisition_commands;
use super::index_commands::render_refresh_command;
use super::index_source_preflight::preflight_resolved_index_sources;
use super::resolved_index_context::resolve_index_context_from_analysis;
use super::resolved_index_context::resolve_index_context_with_inventory;
use sfm_build::dependency_inventory::DependencyInventory;
use sfm_build::dependency_sources::SourceProviderFilter;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::jar_build::engine::select_branch_source_cache_with_home;
use sfm_build::jar_build::engine::select_project_source_cache_with_home;
use sfm_core::artifact_lock::ArtifactLock;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_java_analysis::java_analysis::DEPENDENCY_JAVA_SYMBOL_INDEX_STREAM_SCHEMA;
use sfm_java_analysis::java_analysis::DependencyResolutionSelection;
use sfm_java_analysis::java_analysis::DependencySymbolIndexCompleteness;
use sfm_java_analysis::java_analysis::DependencySymbolIndexQueryOutput;
use sfm_java_analysis::java_analysis::JavaClasspathMode;
use sfm_java_analysis::java_analysis::JavaSymbolIndex;
use sfm_java_analysis::java_analysis::LiveQueryStage;
use sfm_java_analysis::java_analysis::LiveQueryTimings;
use sfm_java_analysis::java_analysis::SymbolQueryCompleteness;
use sfm_java_analysis::java_analysis::build_java_index_sharded;
use sfm_java_analysis::java_analysis::build_live_definition_index_in_process;
use sfm_java_analysis::java_analysis::build_live_definition_index_streaming;
use sfm_java_analysis::java_analysis::scan_dependency_java_symbol_index;
use sfm_java_analysis::java_analysis::scan_generated_dependency_symbol;
use std::collections::BTreeSet;

#[expect(
    clippy::too_many_lines,
    reason = "query orchestration keeps the measured dependency/live stages and both migration paths explicit"
)]
pub(in crate::cli::symbol) fn build_query_index(
    host: &MinecraftToolchainEnvironment,
    selection: &ResolvedSymbolQueryWorkspace,
    include_usages: bool,
    query: DependencySymbolQuery<'_>,
    cancellation_token: &CancellationToken,
    app_home: &AppHome,
    legacy_definition_pipeline: bool,
) -> eyre::Result<SymbolQueryIndex> {
    let streaming_definition = !legacy_definition_pipeline
        && !include_usages
        && matches!(query, DependencySymbolQuery::Definition(_));
    let workspace = &selection.workspace;
    let branch = &selection.branch;
    let project_root = selection.project_root.as_deref();
    let cache_root = selection.cache_root.as_deref();
    let cache_home = selection.cache_home.as_ref();
    let indexed_catalog_project = catalog_project_has_dependency_index(project_root)?;
    if workspace.context.classpath_mode == JavaClasspathMode::Isolated && !indexed_catalog_project {
        let mut index = if streaming_definition {
            let DependencySymbolQuery::Definition(selector) = query else {
                unreachable!("isolated fast path requires a definition selector")
            };
            build_live_definition_index_in_process(workspace, &[], selector)?
        } else if include_usages {
            JavaSymbolIndex::build(workspace)?
        } else {
            JavaSymbolIndex::build_definitions(workspace)?
        };
        let mut project_diagnostics = Vec::new();
        let mut project_incomplete = false;
        if let (Some(project_root), Some(selector)) =
            (project_root, query.exact_generated_selector())
            && !query.has_local_match(&index)
        {
            let selected = select_project_source_cache_with_home(
                project_root,
                cache_root,
                cache_home,
                cancellation_token,
            )?;
            let scan = scan_generated_dependency_symbol(
                project_root,
                &selected.home().0,
                &selector,
                cancellation_token,
            )?;
            project_diagnostics.clone_from(&scan.body.diagnostics);
            project_incomplete = !scan.complete;
            if !scan.body.definitions.is_empty() {
                index = JavaSymbolIndex::build_with_dependencies(
                    workspace,
                    &scan.body,
                    include_usages,
                )?;
            }
        }
        return Ok(SymbolQueryIndex {
            index,
            dependency_index: None,
            project_diagnostics,
            project_incomplete,
        });
    }

    let mut timings = LiveQueryTimings::start(workspace.files.len());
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
    timings.finish(LiveQueryStage::ResolveContext);
    let _live_query_lock = ArtifactLock::acquire_with_cancellation(
        resolved.store.live_query_lock_path(),
        "live Java symbol query",
        cancellation_token.clone(),
    )?;
    timings.finish(LiveQueryStage::AcquireLock);
    let probe = resolved.store.probe(&resolved.identity)?;
    let preflight = preflight_resolved_index_sources(&resolved, &SourceProviderFilter::default())?;
    timings.finish(LiveQueryStage::ProbeSources);
    let complete_definition = probe.loadable && streaming_definition;
    let (loaded, mut prebuilt_live_index) = if complete_definition {
        timings.finish(LiveQueryStage::ReadWorkspaceVocabulary);
        let loaded = load_dependency_query_scan(&resolved, query, true)?;
        timings.finish(LiveQueryStage::ScanDependencyIndex);
        let live_index = build_live_definition_index_streaming(
            workspace,
            &loaded.1.resolution,
            true,
            cancellation_token,
        )?;
        timings.finish(LiveQueryStage::BuildLiveIndex);
        (Some(loaded), Some(live_index))
    } else if probe.loadable {
        let (manifest, payload_path) = resolved.store.validated_payload(
            &resolved.identity,
            DEPENDENCY_JAVA_SYMBOL_INDEX_STREAM_SCHEMA,
        )?;
        let (resolution_identifiers, resolution_member_accesses) = if query.requires_live_members()
        {
            workspace_resolution_vocabulary(workspace)?
        } else {
            (BTreeSet::new(), BTreeSet::new())
        };
        timings.finish(LiveQueryStage::ReadWorkspaceVocabulary);
        let scan = scan_dependency_java_symbol_index(
            &payload_path,
            &resolved.identity,
            &manifest.counts,
            DependencyResolutionSelection::MatchingVocabulary {
                identifiers: &resolution_identifiers,
                member_accesses: &resolution_member_accesses,
            },
            |kind, owner, name, descriptor, qualified_name| {
                query.matches_definition(kind, owner, name, descriptor, qualified_name)
            },
            |kind, owner, name, descriptor, qualified_name| {
                query.matches_usage(kind, owner, name, descriptor, qualified_name)
            },
        )?;
        timings.finish(LiveQueryStage::ScanDependencyIndex);
        (Some((manifest, scan)), None)
    } else {
        timings.finish(LiveQueryStage::ReadWorkspaceVocabulary);
        timings.finish(LiveQueryStage::ScanDependencyIndex);
        (None, None)
    };
    let index = match &loaded {
        Some((_, scan)) if streaming_definition => {
            let live_index = if let Some(index) = prebuilt_live_index.take() {
                index
            } else {
                let index = build_live_definition_index_streaming(
                    workspace,
                    &scan.resolution,
                    query.requires_live_members(),
                    cancellation_token,
                )?;
                timings.finish(LiveQueryStage::BuildLiveIndex);
                index
            };
            let mut live_body = live_index.dependency_body(&[]);
            live_body.definitions.retain(|definition| {
                query.matches_definition(
                    definition.symbol.kind,
                    &definition.symbol.owner,
                    &definition.symbol.name,
                    definition.symbol.descriptor.as_deref(),
                    &definition.symbol.qualified_name,
                )
            });
            live_body.usages.retain(|usage| {
                query.matches_usage(
                    usage.target.kind,
                    &usage.target.owner,
                    &usage.target.name,
                    usage.target.descriptor.as_deref(),
                    &usage.target.qualified_name,
                )
            });
            timings.finish(LiveQueryStage::ScanLiveIndex);
            let index = JavaSymbolIndex::from_sharded_query_bodies(
                workspace.context.clone(),
                live_body,
                scan.body.clone(),
            );
            timings.finish(LiveQueryStage::MergeIndex);
            index
        }
        Some((_, scan)) => {
            let live_artifacts = build_java_index_sharded(
                workspace,
                &resolved.identity,
                &scan.resolution,
                include_usages,
                cancellation_token,
            )?;
            timings.finish(LiveQueryStage::BuildLiveIndex);
            let live_scan = scan_dependency_java_symbol_index(
                live_artifacts.records_path(),
                &resolved.identity,
                live_artifacts.counts(),
                DependencyResolutionSelection::None,
                |kind, owner, name, descriptor, qualified_name| {
                    query.matches_definition(kind, owner, name, descriptor, qualified_name)
                },
                |kind, owner, name, descriptor, qualified_name| {
                    query.matches_usage(kind, owner, name, descriptor, qualified_name)
                },
            )?;
            timings.finish(LiveQueryStage::ScanLiveIndex);
            let index = JavaSymbolIndex::from_sharded_query_bodies(
                workspace.context.clone(),
                live_scan.body,
                scan.body.clone(),
            );
            timings.finish(LiveQueryStage::MergeIndex);
            index
        }
        None if streaming_definition => {
            let index =
                build_live_definition_index_streaming(workspace, &[], true, cancellation_token)?;
            timings.finish(LiveQueryStage::BuildLiveIndex);
            timings.finish(LiveQueryStage::ScanLiveIndex);
            timings.finish(LiveQueryStage::MergeIndex);
            index
        }
        None if include_usages => {
            let index = JavaSymbolIndex::build(workspace)?;
            timings.finish(LiveQueryStage::BuildLiveIndex);
            timings.finish(LiveQueryStage::ScanLiveIndex);
            timings.finish(LiveQueryStage::MergeIndex);
            index
        }
        None => {
            let index = JavaSymbolIndex::build_definitions(workspace)?;
            timings.finish(LiveQueryStage::BuildLiveIndex);
            timings.finish(LiveQueryStage::ScanLiveIndex);
            timings.finish(LiveQueryStage::MergeIndex);
            index
        }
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
    Ok(SymbolQueryIndex {
        index,
        dependency_index: Some(evidence),
        project_diagnostics: Vec::new(),
        project_incomplete: false,
    })
}
