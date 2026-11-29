//! Verify catalog projections concurrently against a single capture of the authored tree.
use super::catalog_project_metadata::CatalogProjectMetadata;
use super::core_catalog::CoreCatalog;
use super::named_root::CatalogPaths;
use super::named_root::check_catalog_roots;
use super::projection_disk_check::OutputTree;
use crate::cancellation::CancellationToken;
use crate::duration_watchdog::DurationWatchdogGuard;
use crate::duration_watchdog::expected_duration_for_phase;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Facet)]
pub struct ProjectionCounts {
    pub selected: usize,
    pub omitted: usize,
}

#[derive(Debug, Facet)]
pub struct MatrixReport {
    projections: usize,
    selected_outputs: usize,
    omitted_outputs: usize,
    elapsed_ms: u64,
}

fn elapsed_millis(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

///
/// # Errors
/// Fails if the verification matrix cannot be prepared or is cancelled.
pub fn verify(
    repo: &Path,
    invocation: &Path,
    jobs: usize,
    cancel: &CancellationToken,
) -> Result<MatrixReport> {
    let _watchdog = DurationWatchdogGuard::start(
        "source project verify",
        expected_duration_for_phase("verify_matrix"),
    );
    let start = Instant::now();
    let catalog = CoreCatalog::load(repo, invocation)?;
    let keys = catalog.catalog.0.keys().cloned().collect::<Vec<_>>();
    let metadata = CatalogProjectMetadata::load(catalog)?;
    let results = verify_selected(&metadata, &keys, jobs, cancel)?;
    let mut report = MatrixReport {
        projections: results.len(),
        selected_outputs: 0,
        omitted_outputs: 0,
        elapsed_ms: elapsed_millis(start),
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
///
/// # Errors
/// Fails if the selected projections cannot be prepared or verification is cancelled.
pub fn verify_selected(
    metadata: &CatalogProjectMetadata,
    keys: &[String],
    jobs: usize,
    cancel: &CancellationToken,
) -> Result<BTreeMap<String, Result<ProjectionCounts>>> {
    ensure!(jobs > 0, "--jobs must be positive");
    let catalog = &metadata.catalog;
    let inventory = &metadata.inventory;
    let selector = metadata
        .inputs
        .validated_selector(&catalog.feature_registry, inventory)?;
    let tree = OutputTree::new(inventory);
    let workers = rayon::ThreadPoolBuilder::new()
        .num_threads(jobs.min(keys.len().max(1)))
        .build()?;
    let started = Instant::now();
    let projects = workers.install(|| {
        keys.par_iter()
            .map(|key| {
                cancel.bail_if_cancelled()?;
                let context = catalog.context(key)?;
                let selection = selector.select(&context)?;
                Ok((key, context, selection))
            })
            .collect::<Result<Vec<_>>>()
    })?;
    tracing::info!(
        workers = workers.current_num_threads(),
        authored_files = inventory.paths.len(),
        elapsed_ms = elapsed_millis(started),
        "selected projection inputs"
    );
    let paths = projects
        .iter()
        .map(|(key, _, selection)| CatalogPaths {
            key,
            selected: selection.inputs.keys().map(String::as_str).collect(),
            omitted: None,
        })
        .collect::<Vec<_>>();
    let policy_start = Instant::now();
    let mut roots =
        check_catalog_roots(&catalog.repo_root, &catalog.catalog, &paths, Some(&workers))?;
    tracing::info!(
        elapsed_ms = elapsed_millis(policy_start),
        "checked projection Git policy"
    );
    let projects = projects
        .into_iter()
        .map(|(key, context, selection)| {
            let root = roots
                .remove(key)
                .unwrap_or_else(|| Err(eyre::eyre!("missing verification root for {key}")));
            (key, context, selection, root)
        })
        .collect::<Vec<_>>();
    let parent = tracing::Span::current();
    Ok(workers.install(|| projects.into_par_iter().map(|(key, context, selection, root)| {
        let _span = tracing::info_span!(parent: &parent, "verify_projection", projection = %key).entered();
        let start = Instant::now();
        let result = (|| -> Result<ProjectionCounts> {
            cancel.bail_if_cancelled()?;
            let root = root?;
            let artifacts = metadata.render_output_bytes(&context, &selection)?;
            let render_ms = elapsed_millis(start);
            let io_start = Instant::now();
            tree.check(&root, &artifacts, &selection.omitted_paths, cancel)?;
            tracing::info!(render_ms, compare_ms = elapsed_millis(io_start), "compared projection files");
            Ok(ProjectionCounts { selected: artifacts.len(), omitted: selection.omitted_paths.len() })
        })();
        tracing::info!(projection = %key, selected = selection.inputs.len(), omitted = selection.omitted_paths.len(), elapsed_ms = elapsed_millis(start), passed = result.is_ok(), "checked projection");
        (key.clone(), result)
    }).collect()))
}
