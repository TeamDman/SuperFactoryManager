use super::DependencySymbolQuery;
use super::resolved_index_context::ResolvedIndexContext;
use sfm_java_analysis::java_analysis::DEPENDENCY_JAVA_SYMBOL_INDEX_STREAM_SCHEMA;
use sfm_java_analysis::java_analysis::DependencyJavaSymbolIndexScan;
use sfm_java_analysis::java_analysis::DependencyResolutionSelection;
use sfm_java_analysis::java_analysis::DependencySymbolIndexManifest;
use sfm_java_analysis::java_analysis::JavaSourceWorkspace;
use sfm_java_analysis::java_analysis::java_identifier_tokens;
use sfm_java_analysis::java_analysis::java_member_access_tokens;
use sfm_java_analysis::java_analysis::scan_dependency_java_symbol_index;
use sfm_lockfile::toolchain_lockfile_schema::parse_document;
use std::collections::BTreeSet;
use std::fs::read_to_string;
use std::path::Path;

pub(super) fn catalog_project_has_dependency_index(
    project_root: Option<&Path>,
) -> eyre::Result<bool> {
    let Some(project_root) = project_root else {
        return Ok(false);
    };
    let lockfile = project_root.join("sfm-toolchain.lock.json");
    if !lockfile.is_file() {
        return Ok(false);
    }
    let document = parse_document(&read_to_string(lockfile)?)?.into_v4();
    Ok(document.dependencies.iter().any(|dependency| {
        dependency
            .components
            .iter()
            .any(|component| !component.source_providers.is_empty())
    }))
}

pub(super) fn load_dependency_query_scan(
    resolved: &ResolvedIndexContext,
    query: DependencySymbolQuery<'_>,
    retain_all_resolution_types: bool,
) -> eyre::Result<(DependencySymbolIndexManifest, DependencyJavaSymbolIndexScan)> {
    let (manifest, payload_path) = resolved.store.validated_payload(
        &resolved.identity,
        DEPENDENCY_JAVA_SYMBOL_INDEX_STREAM_SCHEMA,
    )?;
    let scan = scan_dependency_java_symbol_index(
        &payload_path,
        &resolved.identity,
        &manifest.counts,
        if retain_all_resolution_types {
            DependencyResolutionSelection::AllTypes
        } else {
            DependencyResolutionSelection::None
        },
        |kind, owner, name, descriptor, qualified_name| {
            query.matches_definition(kind, owner, name, descriptor, qualified_name)
        },
        |kind, owner, name, descriptor, qualified_name| {
            query.matches_usage(kind, owner, name, descriptor, qualified_name)
        },
    )?;
    Ok((manifest, scan))
}

pub(super) fn workspace_resolution_vocabulary(
    workspace: &JavaSourceWorkspace,
) -> eyre::Result<(BTreeSet<String>, BTreeSet<String>)> {
    let mut identifiers = BTreeSet::new();
    let mut member_accesses = BTreeSet::new();
    for file in &workspace.files {
        let source = read_to_string(&file.absolute_path)?;
        identifiers.extend(
            java_identifier_tokens(&source)
                .into_iter()
                .map(str::to_owned),
        );
        member_accesses.extend(
            java_member_access_tokens(&source)
                .into_iter()
                .map(str::to_owned),
        );
    }
    Ok((identifiers, member_accesses))
}
