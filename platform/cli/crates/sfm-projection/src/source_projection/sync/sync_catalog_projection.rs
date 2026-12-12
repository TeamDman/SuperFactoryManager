use super::catalog_outputs::existing_omitted_outputs;
use super::catalog_projection_identity::CatalogProjectionIdentity;
use super::output_paths::absolute_root;
use super::output_paths::inspect_output_parents_cached;
use super::output_paths::inspect_root;
use super::projected_artifact::ProjectedArtifact;
use super::read_output::read_regular_file_if_present;
use super::stale_catalog_java;
use super::sync_mode::SyncMode;
use super::sync_report::SyncReport;
use super::validate_artifacts::validate_catalog_artifacts;
use crate::source_projection::core_file_inventory::CoreFileInventory;
use crate::source_projection::manifestation::RenderedProjection;
use crate::source_projection::manifestation::manifest_with_inventory;
use eyre::Result;
use eyre::ensure;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashSet;
use std::path::Path;

/// Synchronize one named projection with the unchanged ownership transaction.
///
/// Production callers first derive the exact destination and Git policy with
/// `named_root::catalog_projection_root`. This low-level writer never adopts a
/// legacy owner, changes a context identity, or deletes stale outputs.
///
/// # Errors
/// Rejects invalid named identities, non-core provenance, unsafe paths and all
/// existing contributor/ownership conflicts before changing destination files.
pub fn sync_catalog_projection(
    destination_root: &Path,
    identity: &CatalogProjectionIdentity,
    artifacts: &BTreeMap<String, ProjectedArtifact>,
    mode: SyncMode,
) -> Result<SyncReport> {
    sync_catalog_selection(
        destination_root,
        identity,
        artifacts,
        &BTreeSet::new(),
        mode,
        None,
    )
}

/// Synchronize selected files and remove only outputs explicitly omitted by this context.
///
/// # Errors
/// Fails if the selected projection cannot be checked or synchronized.
pub fn sync_catalog_selection(
    destination_root: &Path,
    identity: &CatalogProjectionIdentity,
    artifacts: &BTreeMap<String, ProjectedArtifact>,
    omitted: &BTreeSet<String>,
    mode: SyncMode,
    inventory: Option<&CoreFileInventory>,
) -> Result<SyncReport> {
    sync_catalog_selection_with_dirty_policy(
        destination_root,
        identity,
        artifacts,
        omitted,
        mode,
        inventory,
        &None,
    )
}

/// Synchronize selected files and remove omitted outputs under an explicit dirty-output policy.
///
/// # Errors
/// Fails if the selected projection cannot be checked or synchronized.
#[tracing::instrument(
    level = "info",
    skip_all,
    name = "sync_catalog_selection",
    fields(projection = %identity.projection_key, artifacts = artifacts.len())
)]
pub fn sync_catalog_selection_with_dirty_policy(
    destination_root: &Path,
    identity: &CatalogProjectionIdentity,
    artifacts: &BTreeMap<String, ProjectedArtifact>,
    omitted: &BTreeSet<String>,
    mode: SyncMode,
    inventory: Option<&CoreFileInventory>,
    allow_dirty: &Option<Option<String>>,
) -> Result<SyncReport> {
    validate_catalog_artifacts(artifacts)?;
    identity.validate()?;
    let destination_root = absolute_root(destination_root)?;
    inspect_root(&destination_root)?;
    {
        #[cfg(feature = "tracy")]
        let _span = tracing::info_span!("sync_inspect_output_parents").entered();
        let mut checked_parents = HashSet::new();
        let mut checked_ancestors = HashSet::new();
        for path in artifacts.keys() {
            if let Some((parent, _)) = path.rsplit_once('/')
                && checked_parents.insert(parent)
            {
                inspect_output_parents_cached(&destination_root, path, &mut checked_ancestors)?;
            }
        }
    }
    let entries: Vec<(&String, &ProjectedArtifact)> = artifacts.iter().collect();
    let comparisons = {
        #[cfg(feature = "tracy")]
        let _span = tracing::info_span!("sync_compare_artifacts").entered();
        entries
            .par_iter()
            .map(|(path, artifact)| -> Result<(&str, u8)> {
                match read_regular_file_if_present(&destination_root.join(path))? {
                    Some(bytes) if bytes == artifact.output_bytes => Ok((path.as_str(), 0)),
                    Some(_) => Ok((path.as_str(), 1)),
                    None => Ok((path.as_str(), 2)),
                }
            })
            .collect::<Result<Vec<_>>>()?
    };
    let mut report = SyncReport::default();
    for (path, status) in comparisons {
        match status {
            0 => report.unchanged.push(path.to_owned()),
            1 => report.updated.push(path.to_owned()),
            _ => report.created.push(path.to_owned()),
        }
    }
    report.removed = existing_omitted_outputs(&destination_root, omitted.iter())?;
    let stale_generated = {
        #[cfg(feature = "tracy")]
        let _span = tracing::info_span!("sync_stale_catalog_java").entered();
        stale_catalog_java(&destination_root, artifacts, omitted)?
    };
    ensure!(
        stale_generated.is_empty(),
        "obsolete generated Java files are outside the selected catalog output; preserve or reconcile explicitly: [{}]",
        stale_generated.join(", ")
    );
    if mode == SyncMode::Check {
        ensure!(
            !report.needs_write(),
            "generated project differs from selected core inputs: create [{}], update [{}], remove [{}]",
            report.created.join(", "),
            report.updated.join(", "),
            report.removed.join(", ")
        );
        return Ok(report);
    }
    ensure!(
        mode != SyncMode::Reconcile,
        "provenance reconciliation is retired; hydrate contributor changes into the core template and manifest them"
    );
    let repo = destination_root
        .ancestors()
        .find(|path| path.join(".git").exists())
        .ok_or_else(|| eyre::eyre!("projection output is not inside a Git worktree"))?;
    // Matching outputs need no manifestation transaction.
    if !report.needs_write() {
        return Ok(report);
    }
    let dirty_artifacts = report
        .created
        .iter()
        .chain(report.updated.iter())
        .filter_map(|path| {
            artifacts
                .get(path)
                .map(|artifact| (path.clone(), artifact.clone()))
        })
        .collect();
    let projection = RenderedProjection {
        key: identity.projection_key.clone(),
        root: destination_root.clone(),
        artifacts: dirty_artifacts,
        removed: report.removed.iter().cloned().collect(),
    };
    manifest_with_inventory(
        repo,
        &[projection],
        allow_dirty,
        mode == SyncMode::DryRun,
        inventory,
    )?;
    Ok(report)
}
