//! Verify catalog projections concurrently against a single capture of the authored tree.
use super::catalog_project_metadata::CatalogProjectMetadata;
use super::core_catalog::CoreCatalog;
use super::core_inputs::CoreInputSnapshot;
use super::named_root::catalog_selection_root;
use super::sync::existing_omitted_outputs;
use super::sync::inspect_output_parents;
use super::sync::read_regular_file_if_present;
use super::sync::stale_catalog_java;
use crate::cancellation::CancellationToken;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashSet;
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Facet)]
pub(crate) struct ProjectionCounts {
    pub(crate) selected: usize,
    pub(crate) omitted: usize,
}

#[derive(Debug, Facet)]
pub(crate) struct MatrixReport {
    projections: usize,
    selected_outputs: usize,
    omitted_outputs: usize,
    elapsed_ms: u64,
}

pub(crate) fn verify(
    repo: &Path,
    invocation: &Path,
    jobs: Option<usize>,
    cancel: &CancellationToken,
) -> Result<MatrixReport> {
    let start = Instant::now();
    let catalog = CoreCatalog::load(repo, invocation)?;
    let keys = catalog.catalog.0.keys().cloned().collect::<Vec<_>>();
    let metadata = CatalogProjectMetadata::load(catalog)?;
    let results = verify_selected(&metadata, &keys, jobs.unwrap_or(8), cancel)?;
    let mut report = MatrixReport {
        projections: results.len(),
        selected_outputs: 0,
        omitted_outputs: 0,
        elapsed_ms: start.elapsed().as_millis() as u64,
    };
    let mut failures = Vec::new();
    for (key, result) in results {
        match result {
            Ok(count) => {
                report.selected_outputs += count.selected;
                report.omitted_outputs += count.omitted;
            }
            Err(e) => failures.push(format!("{key}: {e:#}")),
        }
    }
    tracing::info!(
        projections = report.projections,
        selected_outputs = report.selected_outputs,
        omitted_outputs = report.omitted_outputs,
        elapsed_ms = report.elapsed_ms,
        failed = failures.len(),
        "projection matrix finished"
    );
    ensure!(
        failures.is_empty(),
        "projection verification failed:\n{}",
        failures.join("\n")
    );
    Ok(report)
}

#[tracing::instrument(skip_all, name = "verify_projection_matrix", fields(projections = keys.len(), jobs))]
pub(crate) fn verify_selected(
    metadata: &CatalogProjectMetadata,
    keys: &[String],
    jobs: usize,
    cancel: &CancellationToken,
) -> Result<BTreeMap<String, Result<ProjectionCounts>>> {
    ensure!(jobs > 0, "--jobs must be positive");
    let catalog = &metadata.catalog;
    let selector = metadata
        .inputs
        .validated_selector(&catalog.feature_registry)?;
    let mut path_checks = CoreInputSnapshot::default();
    let inventory = &metadata.inventory;
    tracing::info!(
        authored_files = inventory.paths.len(),
        "captured template tree"
    );
    let mut projects = Vec::with_capacity(keys.len());
    for key in keys {
        cancel.bail_if_cancelled()?;
        let context = catalog.context(key)?;
        let selection = selector.select_with_snapshot(&context, inventory, &mut path_checks)?;
        projects.push((key, context, selection));
    }
    let parent = tracing::Span::current();
    let workers = rayon::ThreadPoolBuilder::new()
        .num_threads(jobs.min(projects.len().max(1)))
        .build()?;
    Ok(workers.install(|| projects.par_iter().map(|(key,context,selection)|{
        let _span = tracing::info_span!(parent: &parent, "verify_projection", projection = %key).entered();
        let start = Instant::now();
        let result = (|| -> Result<ProjectionCounts> {
            cancel.bail_if_cancelled()?;
            let artifacts = metadata.render(context,selection)?;
            // A passing check has no present omitted outputs. A present one fails below,
            // independently of the Git policy that a subsequent removal would require.
            let root = catalog_selection_root(&catalog.repo_root,&catalog.catalog,key,&artifacts,&BTreeSet::new())?;
            let mut checked = HashSet::new();
            let mut differences = Vec::new();
            for (path, artifact) in &artifacts {
                cancel.bail_if_cancelled()?;
                if checked.insert(path.rsplit_once('/').map(|(dir,_)|dir)) {
                    inspect_output_parents(&root,path)?;
                }
                if read_regular_file_if_present(&root.join(path))?.as_deref() != Some(artifact.output_bytes.as_slice()) {
                    differences.push(path.clone());
                }
            }
            differences.extend(existing_omitted_outputs(&root,&selection.omitted_paths)?);
            differences.extend(stale_catalog_java(&root,&artifacts,&selection.omitted_paths)?);
            ensure!(differences.is_empty(),"{} changed, missing or obsolete outputs: {}",differences.len(),differences.join(", "));
            Ok(ProjectionCounts {selected:artifacts.len(),omitted:selection.omitted_paths.len()})
        })();
        tracing::info!(projection = %key, selected = selection.inputs.len(), omitted = selection.omitted_paths.len(), elapsed_ms = start.elapsed().as_millis() as u64, passed=result.is_ok(),"checked projection");
        ((*key).clone(),result)
    }).collect()))
}
