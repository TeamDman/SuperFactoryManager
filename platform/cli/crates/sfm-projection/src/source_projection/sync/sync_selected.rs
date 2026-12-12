//! Parallel, catalog-shared projection synchronization.
//!
//! Renders and compares selected projections concurrently from one captured
//! `CatalogProjectMetadata`, validates Git roots in a single shared repository
//! open, and batches dirty-tree checks across only projections with pending writes.

use super::SyncProjectionOutcome;
use super::SyncReport;
use crate::cancellation::CancellationToken;
use crate::source_projection::catalog_project_metadata::CatalogProjectMetadata;
use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::core_inputs::CoreSelection;
use crate::source_projection::manifestation::apply_checked_writes;
use crate::source_projection::manifestation::dirty_paths;
use crate::source_projection::manifestation::permits_dirty;
use crate::source_projection::named_root::CatalogPaths;
use crate::source_projection::named_root::check_catalog_roots;
use crate::source_projection::projection_disk_check::OutputTree;
use crate::source_projection::projection_name::ProjectionName;
use eyre::Result;
use eyre::ensure;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;
use tracing::Span;

type PendingOutputChange = (PathBuf, String, Option<Vec<u8>>);

struct PreparedProjectionSync {
    root_relative: String,
    report: SyncReport,
    changes: Vec<PendingOutputChange>,
}

/// Synchronize selected catalog projections concurrently from one shared capture.
///
/// When `stop_on_error` is `true`, projections after the first failure are marked
/// skipped and receive no filesystem writes, preserving sequential stop semantics.
///
/// # Errors
/// Fails when job count or `--allow-dirty` selector is invalid, shared catalog
/// setup fails, or cancellation is requested.
#[expect(
    clippy::too_many_lines,
    reason = "Keep batched diff, dirty-check, and parallel write boundaries explicit in one transaction"
)]
#[tracing::instrument(
    level = "info",
    skip_all,
    name = "sync_selected_projections",
    fields(projections = keys.len(), jobs)
)]
pub fn sync_selected(
    metadata: &CatalogProjectMetadata,
    keys: &[String],
    jobs: usize,
    allow_dirty: &Option<Option<String>>,
    stop_on_error: bool,
    cancel: &CancellationToken,
) -> Result<Vec<(String, SyncProjectionOutcome)>> {
    ensure!(jobs > 0, "--read-workers must be positive");
    if let Some(Some(selector)) = allow_dirty {
        ProjectionName::validate(selector)?;
    }
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    cancel.bail_if_cancelled()?;
    let catalog = &metadata.catalog;
    let inventory = &metadata.inventory;
    let repo = checked_directory(catalog.repo_root.as_path())?;
    let selector = metadata
        .inputs
        .validated_selector(&catalog.feature_registry, inventory)?;
    let tree = OutputTree::new(inventory);
    let workers = rayon::ThreadPoolBuilder::new()
        .num_threads(jobs.min(keys.len().max(1)))
        .build()?;

    let selections = workers.install(|| {
        keys.par_iter()
            .map(|key| {
                cancel.bail_if_cancelled()?;
                let context = catalog.context(key)?;
                let selection = selector.select(&context)?;
                Ok((key.as_str(), context, selection))
            })
            .collect::<Result<Vec<_>>>()
    })?;

    let paths = selections
        .iter()
        .map(|(key, _, selection)| CatalogPaths {
            key,
            selected: selection.inputs.keys().map(String::as_str).collect(),
            // OutputTree::diff discovers any existing omitted files in its single walk;
            // only those present removals need Git policy verification below.
            omitted: None,
        })
        .collect::<Vec<_>>();
    let mut roots =
        check_catalog_roots(&catalog.repo_root, &catalog.catalog, &paths, Some(&workers))?;
    let work = selections
        .into_iter()
        .map(|(key, context, selection)| {
            let root = roots
                .remove(key)
                .unwrap_or_else(|| Err(eyre::eyre!("missing sync root for {key}")));
            (key, context, selection, root)
        })
        .collect::<Vec<_>>();

    let parent = Span::current();
    let prepared: Vec<(&str, Result<PreparedProjectionSync>)> = workers.install(|| {
        work.into_par_iter()
            .map(|(key, context, selection, root)| {
                let _span =
                    tracing::info_span!(parent: &parent, "sync_projection_diff", projection = key)
                        .entered();
                let outcome =
                    prepare_one(&repo, metadata, &tree, &context, &selection, root, cancel);
                (key, outcome)
            })
            .collect()
    });

    cancel.bail_if_cancelled()?;
    let removal_policy_paths: Vec<CatalogPaths<'_>> = prepared
        .iter()
        .filter_map(|(key, outcome)| match outcome {
            Ok(item) if !item.report.removed.is_empty() => Some(CatalogPaths {
                key,
                selected: item.report.removed.iter().map(String::as_str).collect(),
                omitted: None,
            }),
            _ => None,
        })
        .collect();
    let mut removal_policy_errors = if removal_policy_paths.is_empty() {
        BTreeMap::new()
    } else {
        check_catalog_roots(
            &catalog.repo_root,
            &catalog.catalog,
            &removal_policy_paths,
            Some(&workers),
        )?
    };
    let mut prepared = prepared;
    for (key, outcome) in &mut prepared {
        if let Some(Err(error)) = removal_policy_errors.remove(*key) {
            *outcome = Err(error);
        }
    }
    let mut dirty_roots = Vec::new();
    for (_, outcome) in &prepared {
        match outcome {
            Ok(item) if !item.changes.is_empty() => dirty_roots.push(item.root_relative.clone()),
            Err(_) if stop_on_error => break,
            Ok(_) | Err(_) => {}
        }
    }
    let dirty = if dirty_roots.is_empty() {
        BTreeSet::new()
    } else {
        dirty_paths(&repo, &dirty_roots)?
    };

    let mut outcomes = Vec::with_capacity(prepared.len());
    let mut pending_writes: Vec<(usize, Vec<PendingOutputChange>)> = Vec::new();
    let mut stopped = false;
    for (index, (key, outcome)) in prepared.into_iter().enumerate() {
        if stopped {
            outcomes.push((
                key.to_owned(),
                SyncProjectionOutcome::Skipped("stopped after first failed stage".to_owned()),
            ));
            continue;
        }
        match outcome {
            Err(error) => {
                outcomes.push((
                    key.to_owned(),
                    SyncProjectionOutcome::Failed(format!("{error:#}")),
                ));
                if stop_on_error {
                    stopped = true;
                }
            }
            Ok(item) => {
                if item.changes.is_empty() {
                    outcomes.push((
                        key.to_owned(),
                        SyncProjectionOutcome::Synced {
                            report: item.report,
                            writes_performed: false,
                        },
                    ));
                    continue;
                }
                if let Some(blocked) = item.changes.iter().find(|(_, repo_rel, _)| {
                    dirty.contains(repo_rel) && !permits_dirty(allow_dirty, repo_rel)
                }) {
                    let reason = format!(
                        "dirty projection output `{}`; use --allow-dirty with an explicit optional path to overwrite",
                        blocked.1
                    );
                    outcomes.push((key.to_owned(), SyncProjectionOutcome::Failed(reason)));
                    if stop_on_error {
                        stopped = true;
                    }
                    continue;
                }
                pending_writes.push((index, item.changes));
                outcomes.push((
                    key.to_owned(),
                    SyncProjectionOutcome::Synced {
                        report: item.report,
                        writes_performed: true,
                    },
                ));
            }
        }
    }

    if !pending_writes.is_empty() {
        let write_results: Vec<(usize, Result<()>)> = workers.install(|| {
            pending_writes
                .into_par_iter()
                .map(|(index, changes)| (index, apply_checked_writes(changes)))
                .collect()
        });
        for (index, result) in write_results {
            if let Err(error) = result {
                outcomes[index].1 = SyncProjectionOutcome::Failed(format!("{error:#}"));
            }
        }
    }

    Ok(outcomes)
}

fn prepare_one(
    repo: &Path,
    metadata: &CatalogProjectMetadata,
    tree: &OutputTree,
    context: &ProjectionContext,
    selection: &CoreSelection,
    root: Result<PathBuf>,
    cancel: &CancellationToken,
) -> Result<PreparedProjectionSync> {
    cancel.bail_if_cancelled()?;
    let root = root?;
    let root_relative = root
        .strip_prefix(repo)?
        .to_str()
        .ok_or_else(|| eyre::eyre!("projection root is not UTF-8"))?
        .replace('\\', "/");
    let artifacts = metadata.render_output_bytes(context, selection)?;
    let (report, stale_generated) =
        tree.diff(&root, &artifacts, &selection.omitted_paths, cancel)?;
    ensure!(
        stale_generated.is_empty(),
        "obsolete generated Java files are outside the selected catalog output; preserve or reconcile explicitly: [{}]",
        stale_generated.join(", ")
    );
    let mut changes = Vec::new();
    for relative in report.created.iter().chain(report.updated.iter()) {
        let bytes = artifacts
            .get(relative)
            .ok_or_else(|| eyre::eyre!("missing rendered bytes for {relative}"))?;
        let destination = root.join(relative);
        let repo_rel = format!("{root_relative}/{relative}");
        changes.push((destination, repo_rel, Some(bytes.as_ref().to_vec())));
    }
    for relative in &report.removed {
        let destination = root.join(relative);
        let repo_rel = format!("{root_relative}/{relative}");
        changes.push((destination, repo_rel, None));
    }
    Ok(PreparedProjectionSync {
        root_relative,
        report,
        changes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git_fixture;
    use crate::source_projection::core_catalog::CoreCatalog;
    use crate::source_projection::core_catalog::fixture_catalog_json;
    use crate::source_projection::core_inputs::CORE_ROOT;
    use crate::source_projection::projection_definitions::CATALOG_PATH;
    use std::fs;

    fn init_two_projection_fixture() -> Result<tempfile::TempDir> {
        let repo = tempfile::tempdir()?;
        let core = repo.path().join(CORE_ROOT);
        fs::create_dir_all(core.join("src/main/java"))?;
        fs::create_dir_all(core.join("gradle/wrapper"))?;
        fs::create_dir_all(repo.path().join(CATALOG_PATH).parent().unwrap())?;
        fs::write(
            repo.path().join(CATALOG_PATH),
            fixture_catalog_json(
                r#"{
                    "rel/mc-1.19.2":{"minecraft_version":"1.19.2","mod_version":"4.35.0","environment":"release","features":[]},
                    "rel/mc-1.19.4":{"minecraft_version":"1.19.4","mod_version":"4.35.0","environment":"release","features":[]}
                }"#,
                "{}",
            ),
        )?;
        for required in [
            "build.gradle",
            "gradlew",
            "gradlew.bat",
            "sfm-toolchain.lock.json",
            "gradle/wrapper/gradle-wrapper.jar",
        ] {
            fs::write(core.join(required), "stub\n")?;
        }
        fs::write(
            core.join("gradle/wrapper/gradle-wrapper.properties"),
            "distributionUrl=https\\://services.gradle.org/distributions/gradle-8.8-bin.zip\n",
        )?;
        fs::write(
            core.join("settings.gradle"),
            "rootProject.name = \"sfm-@@sfm.projection.minecraft_version@@\"\n",
        )?;
        fs::write(
            core.join("gradle.properties"),
            "minecraft_version=@@sfm.projection.minecraft_version@@\n",
        )?;
        fs::write(core.join("src/main/java/Mod.java"), "class Mod {}\n")?;
        git_fixture::init(repo.path());
        Ok(repo)
    }

    #[test]
    fn parallel_sync_creates_reuses_and_enforces_dirty_and_stop_policies() -> Result<()> {
        let repo = init_two_projection_fixture()?;
        let core = repo.path().join(CORE_ROOT);

        let keys = vec!["rel/mc-1.19.2".to_owned(), "rel/mc-1.19.4".to_owned()];
        let cancel = CancellationToken::new();
        let metadata = CatalogProjectMetadata::load(CoreCatalog::load(repo.path(), repo.path())?)?;
        let created = sync_selected(&metadata, &keys, 2, &None, true, &cancel)?;
        assert_eq!(created.len(), 2);
        for (_, outcome) in &created {
            let SyncProjectionOutcome::Synced {
                report,
                writes_performed,
            } = outcome
            else {
                panic!("expected initial sync success: {outcome:?}");
            };
            assert!(*writes_performed);
            assert!(
                report
                    .created
                    .iter()
                    .any(|path| path == "src/main/java/Mod.java")
            );
        }

        let warm = sync_selected(&metadata, &keys, 2, &None, true, &cancel)?;
        for (_, outcome) in &warm {
            let SyncProjectionOutcome::Synced {
                report,
                writes_performed,
            } = outcome
            else {
                panic!("expected warm sync success: {outcome:?}");
            };
            assert!(!*writes_performed);
            assert!(
                report
                    .unchanged
                    .iter()
                    .any(|path| path == "src/main/java/Mod.java")
            );
        }

        let p1 = repo
            .path()
            .join("platform/minecraft/projections/rel/mc-1.19.2/src/main/java/Mod.java");
        let p2 = repo
            .path()
            .join("platform/minecraft/projections/rel/mc-1.19.4/src/main/java/Mod.java");
        fs::write(&p1, "class Dirty {}\n")?;
        fs::write(core.join("src/main/java/Mod.java"), "class Updated {}\n")?;
        let metadata = CatalogProjectMetadata::load(CoreCatalog::load(repo.path(), repo.path())?)?;
        let blocked = sync_selected(&metadata, &keys, 2, &None, true, &cancel)?;
        assert!(matches!(blocked[0].1, SyncProjectionOutcome::Failed(_)));
        assert!(matches!(blocked[1].1, SyncProjectionOutcome::Skipped(_)));
        assert_eq!(fs::read_to_string(&p1)?, "class Dirty {}\n");
        assert!(fs::read_to_string(&p2)?.ends_with("class Mod {}\n"));

        let allowed = sync_selected(&metadata, &keys, 2, &Some(None), true, &cancel)?;
        for (_, outcome) in &allowed {
            assert!(matches!(
                outcome,
                SyncProjectionOutcome::Synced {
                    writes_performed: true,
                    ..
                }
            ));
        }
        assert!(fs::read_to_string(&p1)?.ends_with("class Updated {}\n"));
        assert!(fs::read_to_string(&p2)?.ends_with("class Updated {}\n"));
        Ok(())
    }
}
