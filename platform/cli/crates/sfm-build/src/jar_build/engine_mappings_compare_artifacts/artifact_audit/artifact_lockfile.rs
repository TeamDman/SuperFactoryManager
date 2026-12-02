use super::artifact_lock_entries::artifact_lock_entry_from_cache_path;
use super::artifact_lock_entries::artifact_lock_entry_from_plan_artifact;
use super::artifact_lock_entries::migrate_locked_artifact;
use super::artifact_lock_entries::portable_cache_path;
use super::artifact_lock_entries::push_artifact_lock_entry;
use super::artifact_lock_entries::should_record_extra_cache_artifact;
use super::project_lockfile_for_audit::project_current_lockfile_for_audit;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::toolchain_lockfile_schema;
use eyre::Context as _;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use sfm_lockfile::ArtifactLockfile;
use sfm_lockfile::DependencyLockEntry;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use tracing::debug;
use tracing::debug_span;
use tracing::info;
use tracing::instrument;

pub(in crate::jar_build::engine) fn write_artifact_lockfile(plan: &BuildPlan) -> eyre::Result<()> {
    write_artifact_lockfile_with_extra_cache_paths(plan, &[])
}

#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    fields(
        branch = %plan.target_label(),
        mc = %plan.minecraft_version,
        artifacts = plan.artifacts.len(),
        dependencies = plan.dependencies.len(),
        extra_cache_paths = extra_cache_paths.len(),
    )
)]
pub(in crate::jar_build::engine) fn write_artifact_lockfile_with_extra_cache_paths(
    plan: &BuildPlan,
    extra_cache_paths: &[PathBuf],
) -> eyre::Result<()> {
    if plan.identity.is_catalog_owned() {
        plan.recheck_named_inputs()?;
        return Ok(());
    }
    if let Ok(input) = fs::read_to_string(&plan.lockfile_path)
        && toolchain_lockfile_schema::parse_document(&input).is_ok()
    {
        if !plan.refresh {
            debug!(target: ENGINE_TRACE_TARGET,
                lockfile = %plan.lockfile_path.display(),
                "schema v4 lockfile is declaration-owned; use --refresh to update resolved artifact evidence"
            );
            return Ok(());
        }
        let resolved = build_artifact_lockfile(plan, extra_cache_paths)?;
        let output = refresh_maintained_lockfile_document(&input, &resolved)?;
        let artifact_count = toolchain_lockfile_schema::parse_document(&output)?
            .into_v4()
            .artifacts
            .len();
        fs::write(&plan.lockfile_path, output)
            .wrap_err_with(|| format!("Failed to write {}", plan.lockfile_path.display()))?;
        info!(target: ENGINE_TRACE_TARGET,
            "Maintained schema v4 lockfile: {} ({} artifacts after explicit refresh)",
            plan.lockfile_path.display(),
            artifact_count
        );
        return Ok(());
    }
    let lockfile = build_artifact_lockfile(plan, extra_cache_paths)?;
    if let Some(parent) = plan.lockfile_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(
        &plan.lockfile_path,
        facet_json::to_string_pretty(&lockfile)?,
    )
    .wrap_err_with(|| format!("Failed to write {}", plan.lockfile_path.display()))?;
    info!(target: ENGINE_TRACE_TARGET,
        "Artifact lockfile: {} ({} artifacts)",
        plan.lockfile_path.display(),
        lockfile.artifacts.len()
    );
    Ok(())
}

pub(in crate::jar_build::engine) fn refresh_maintained_lockfile_document(
    input: &str,
    resolved: &ArtifactLockfile,
) -> eyre::Result<String> {
    toolchain_lockfile_schema::parse_document(input)?
        .into_v4()
        .refresh_resolved_artifacts(resolved)?
        .to_canonical_json()
}

#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "debug",
    skip_all,
    fields(
        branch = %plan.target_label(),
        mc = %plan.minecraft_version
    )
)]
#[expect(
    clippy::too_many_lines,
    reason = "Lockfile construction deliberately keeps artifact/dependency/extra sections in one pass."
)]
pub(in crate::jar_build::engine) fn build_artifact_lockfile(
    plan: &BuildPlan,
    extra_cache_paths: &[PathBuf],
) -> eyre::Result<ArtifactLockfile> {
    eyre::ensure!(
        !plan.identity.is_catalog_owned(),
        "immutable catalog project cannot enter an artifact lock writer"
    );
    let mut artifacts = Vec::new();
    let mut entries = Vec::new();
    if let Some(existing_lockfile) = &plan.lockfile {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "artifact_lock_migrate_entries",
            entries = existing_lockfile.artifacts.len()
        )
        .entered();
        entries.extend(
            existing_lockfile
                .artifacts
                .par_iter()
                .map(|locked| migrate_locked_artifact(plan, locked).map(Some))
                .collect::<Vec<eyre::Result<_>>>()
                .into_iter()
                .collect::<eyre::Result<Vec<_>>>()
                .wrap_err("Failed to migrate artifact lock entry")?,
        );
    }
    {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "artifact_lock_plan_entries", entries = plan.artifacts.len())
                .entered();
        entries.extend(
            plan.artifacts
                .par_iter()
                .map(|artifact| artifact_lock_entry_from_plan_artifact(plan, artifact).map(Some))
                .collect::<Vec<eyre::Result<_>>>()
                .into_iter()
                .collect::<eyre::Result<Vec<_>>>()
                .wrap_err("Failed to build planned artifact lock entry")?,
        );
    };
    {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "artifact_lock_dependency_entries",
            entries = plan.dependencies.len()
        )
        .entered();
        entries.extend(
            plan.dependencies
                .par_iter()
                .map(|dependency| {
                    artifact_lock_entry_from_cache_path(
                        plan,
                        &dependency.cache_path,
                        Some(&dependency.resolved_notation),
                    )
                    .map(Some)
                })
                .collect::<Vec<eyre::Result<_>>>()
                .into_iter()
                .collect::<eyre::Result<Vec<_>>>()
                .wrap_err("Failed to build dependency artifact lock entry")?,
        );
    };
    {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "artifact_lock_extra_entries",
            entries = extra_cache_paths.len()
        )
        .entered();
        entries.extend(
            extra_cache_paths
                .par_iter()
                .map(|path| {
                    if should_record_extra_cache_artifact(plan, path)? {
                        artifact_lock_entry_from_cache_path(plan, path, None).map(Some)
                    } else {
                        Ok(None)
                    }
                })
                .collect::<Vec<eyre::Result<_>>>()
                .into_iter()
                .collect::<eyre::Result<Vec<_>>>()
                .wrap_err("Failed to build extra artifact lock entry")?,
        );
    };

    for entry in entries.into_iter().flatten() {
        push_artifact_lock_entry(&mut artifacts, entry);
    }

    artifacts.sort_by(|left, right| {
        (
            left.coordinate.as_deref(),
            left.repository.as_deref(),
            left.cache_path.as_path(),
        )
            .cmp(&(
                right.coordinate.as_deref(),
                right.repository.as_deref(),
                right.cache_path.as_path(),
            ))
    });

    Ok(ArtifactLockfile {
        neoform: plan.lockfile.as_ref().and_then(|lock| lock.neoform.clone()),
        schema_version: toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
        minecraft_version: plan.minecraft_version.to_string(),
        maven_cache_dir: portable_cache_path(plan, &plan.maven_cache_dir),
        allow_local_artifact_cache: plan.allow_local_artifact_cache,
        repositories: plan.repositories.clone(),
        dependencies: plan
            .dependencies
            .iter()
            .map(|dependency| DependencyLockEntry {
                configuration: dependency.configuration.clone(),
                notation: dependency.notation.clone(),
                resolved_notation: dependency.resolved_notation.clone(),
                source: dependency.source.clone(),
                dynamic_version: dependency.dynamic_version,
                cache_path: portable_cache_path(plan, &dependency.cache_path),
            })
            .collect(),
        artifacts,
    })
}

pub(in crate::jar_build::engine) fn read_optional_artifact_lockfile(
    path: &Path,
    expected_version: Option<&str>,
) -> eyre::Result<Option<ArtifactLockfile>> {
    if !path.is_file() {
        return Ok(None);
    }
    let content =
        fs::read_to_string(path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    let current = toolchain_lockfile_schema::read_current(&content)?;
    let minecraft_version = current.minecraft_version()?.to_owned();
    let lockfile = project_current_lockfile_for_audit(current, &minecraft_version);
    if let Some(expected) = expected_version {
        eyre::ensure!(
            lockfile.minecraft_version == expected,
            "Lockfile {} is for Minecraft {}, but this plan is for {expected}",
            path.display(),
            lockfile.minecraft_version
        );
    }
    Ok(Some(lockfile))
}
