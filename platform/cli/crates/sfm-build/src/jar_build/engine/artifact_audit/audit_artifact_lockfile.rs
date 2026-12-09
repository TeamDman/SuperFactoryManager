use super::artifact_audit_issue_kind::ArtifactAuditIssueKind;
use super::artifact_audit_report::ArtifactAuditReport;
use super::locked_artifact_validation::validate_weak_mod_metadata;
use super::target_artifact_audit_report::TargetArtifactAuditReport;
use crate::branch_targets::WorktreeTarget;
use crate::cancellation::CancellationToken;
use crate::jar_build::ArtifactAuditOptions;
use crate::jar_build::engine::engine_mappings_compare_artifacts::acquire_artifact_path_read_lock_cancellable;
use crate::jar_build::engine::engine_mappings_compare_artifacts::read_artifact_provenance;
use crate::jar_build::engine::engine_mappings_compare_artifacts::read_optional_artifact_lockfile;
use crate::jar_build::engine::engine_mappings_compare_artifacts::source_git_provenance;
use crate::jar_build::engine::engine_plan::common_toolchain_cache_dir;
use crate::jar_build::engine::model::ArtifactProvenance;
use crate::jar_build::engine::source_build_output;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use sfm_core::hash::ContentHash;
use sfm_lockfile::ArtifactLockEntry;
use sfm_lockfile::ArtifactSource;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

fn current_locked_artifact_path(
    artifact: &ArtifactLockEntry,
    minecraft_dir: &Path,
    common_cache_dir: &Path,
) -> eyre::Result<PathBuf> {
    let cache_path =
        resolve_locked_artifact_path(&artifact.cache_path, minecraft_dir, common_cache_dir);
    if cache_path.is_file() {
        return Ok(cache_path);
    }
    if let (Some(source_git), Some(source_build)) = (&artifact.source_git, &artifact.source_build) {
        let source_root =
            resolve_locked_artifact_path(&source_git.root, minecraft_dir, common_cache_dir);
        let source_output = source_build_output::resolve(&source_root, &source_build.output_path)?;
        if source_output.is_file() {
            return Ok(source_output);
        }
    }
    eyre::bail!(
        "Locked artifact {} is missing and no source-build output is available",
        artifact_label(artifact)
    );
}

pub(in crate::jar_build::engine) fn audit_artifacts_for_target(
    options: &ArtifactAuditOptions,
    target: &WorktreeTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<TargetArtifactAuditReport> {
    let worktree_path = target.worktree_path.as_path().to_path_buf();
    let minecraft_dir = if options.selection.is_projection() {
        worktree_path.clone()
    } else {
        worktree_path.join("platform").join("minecraft")
    };
    let expected_version =
        if !options.selection.is_projection() && worktree_path.join(CATALOG_PATH).is_file() {
            None
        } else {
            Some(target.mc_version.as_deref().ok_or_else(|| {
                eyre::eyre!(
                    "Missing minecraft_version in {}",
                    minecraft_dir.join("gradle.properties").display()
                )
            })?)
        };
    let lockfile_path = minecraft_dir.join("sfm-toolchain.lock.json");
    let common_cache_dir = common_toolchain_cache_dir(&options.cache_home);
    let report = audit_artifact_lockfile(
        &lockfile_path,
        &minecraft_dir,
        &common_cache_dir,
        expected_version,
        options.require_portable_artifacts,
        cancellation_token,
    )?;

    Ok(TargetArtifactAuditReport {
        branch_name: target.branch.clone(),
        worktree_path,
        report,
    })
}

pub(in crate::jar_build::engine) fn audit_artifact_lockfile(
    lockfile_path: &Path,
    minecraft_dir: &Path,
    common_cache_dir: &Path,
    expected_version: Option<&str>,
    require_portable_artifacts: bool,
    cancellation_token: &CancellationToken,
) -> eyre::Result<ArtifactAuditReport> {
    let mut report = ArtifactAuditReport::new(lockfile_path.to_path_buf());
    let Some(lockfile) = read_optional_artifact_lockfile(lockfile_path, expected_version)? else {
        report.push_error(
            ArtifactAuditIssueKind::LockfileMissing,
            None,
            None,
            lockfile_path,
            format!("Artifact lockfile is missing: {}", lockfile_path.display()),
        );
        report.finalize(require_portable_artifacts);
        return Ok(report);
    };

    report.total_artifacts = lockfile.artifacts.len();
    let locked_artifact_paths = lockfile
        .artifacts
        .iter()
        .map(|artifact| artifact.cache_path.clone())
        .collect::<BTreeSet<_>>();
    for dependency in &lockfile.dependencies {
        if !locked_artifact_paths.contains(&dependency.cache_path) {
            report.push_error(
                ArtifactAuditIssueKind::DependencyArtifactMissing,
                Some(dependency.resolved_notation.clone()),
                None,
                &dependency.cache_path,
                format!(
                    "Dependency {} points at {}, but no locked artifact records that cache path",
                    dependency.resolved_notation,
                    dependency.cache_path.display()
                ),
            );
        }
    }

    for artifact in &lockfile.artifacts {
        audit_locked_artifact(
            &mut report,
            artifact,
            minecraft_dir,
            common_cache_dir,
            require_portable_artifacts,
            cancellation_token,
        )?;
    }

    report.finalize(require_portable_artifacts);
    Ok(report)
}

fn audit_locked_artifact(
    report: &mut ArtifactAuditReport,
    artifact: &ArtifactLockEntry,
    minecraft_dir: &Path,
    common_cache_dir: &Path,
    require_portable_artifacts: bool,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    if !artifact.source.is_fresh_slate_portable() {
        let message = format!(
            "Artifact {} has {} provenance",
            artifact_label(artifact),
            artifact.source.label()
        );
        if require_portable_artifacts {
            report.push_error(
                ArtifactAuditIssueKind::NonPortableProvenance,
                artifact.coordinate.clone(),
                Some(artifact.source.clone()),
                &artifact.cache_path,
                message,
            );
        } else {
            report.push_warning(
                ArtifactAuditIssueKind::NonPortableProvenance,
                artifact.coordinate.clone(),
                Some(artifact.source.clone()),
                &artifact.cache_path,
                message,
            );
        }
    }

    let cache_path =
        resolve_locked_artifact_path(&artifact.cache_path, minecraft_dir, common_cache_dir);
    let artifact_path = if cache_path.is_file() {
        cache_path
    } else if let Ok(source_output) =
        current_locked_artifact_path(artifact, minecraft_dir, common_cache_dir)
    {
        source_output
    } else {
        report.push_error(
            ArtifactAuditIssueKind::ArtifactMissing,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            &cache_path,
            format!("Locked artifact is missing: {}", cache_path.display()),
        );
        return Ok(());
    };

    let _cache_read_lock =
        acquire_artifact_path_read_lock_cancellable(None, &artifact_path, cancellation_token)?;
    let actual_hash = ContentHash::from_path(&artifact_path, artifact.hash.algorithm)?;
    if actual_hash != artifact.hash {
        if let Some(weak) = artifact.weak.as_ref() {
            validate_weak_mod_metadata(&artifact_path, weak)?;
            report.push_warning(
                ArtifactAuditIssueKind::ArtifactHashMismatch,
                artifact.coordinate.clone(),
                Some(artifact.source.clone()),
                &artifact_path,
                format!(
                    "Weak artifact {} has content hash {}, but lockfile records {}; mod metadata matched {} {}",
                    artifact_path.display(),
                    actual_hash,
                    artifact.hash,
                    weak.mod_id,
                    weak.version
                ),
            );
        } else {
            report.push_error(
                ArtifactAuditIssueKind::ArtifactHashMismatch,
                artifact.coordinate.clone(),
                Some(artifact.source.clone()),
                &artifact_path,
                format!(
                    "Locked artifact {} has content hash {}, but lockfile requires {}",
                    artifact_path.display(),
                    actual_hash,
                    artifact.hash
                ),
            );
            return Ok(());
        }
    }
    report.verified_artifacts += 1;

    if let Some(provenance) = read_artifact_provenance(&artifact_path)? {
        audit_artifact_provenance_sidecar(report, artifact, &artifact_path, &provenance);
    }

    audit_original_source_artifact(report, artifact)?;
    Ok(())
}

fn audit_artifact_provenance_sidecar(
    report: &mut ArtifactAuditReport,
    artifact: &ArtifactLockEntry,
    cache_path: &Path,
    provenance: &ArtifactProvenance,
) {
    if provenance.hash != artifact.hash {
        report.push_error(
            ArtifactAuditIssueKind::ProvenanceHashMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            cache_path,
            format!(
                "Artifact provenance sidecar for {} records SHA-1 {}, but lockfile requires {}",
                cache_path.display(),
                provenance.hash,
                artifact.hash
            ),
        );
    }
    if provenance.source != artifact.source {
        report.push_error(
            ArtifactAuditIssueKind::ProvenanceMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            cache_path,
            format!(
                "Artifact provenance sidecar for {} records source {}, but lockfile requires {}",
                cache_path.display(),
                provenance.source.label(),
                artifact.source.label()
            ),
        );
    }
    if let (Some(sidecar_coordinate), Some(lock_coordinate)) =
        (&provenance.coordinate, &artifact.coordinate)
        && sidecar_coordinate != lock_coordinate
    {
        report.push_error(
            ArtifactAuditIssueKind::ProvenanceMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            cache_path,
            format!(
                "Artifact provenance sidecar for {} records coordinate {}, but lockfile requires {}",
                cache_path.display(),
                sidecar_coordinate,
                lock_coordinate
            ),
        );
    }
    if provenance.source_relative_path != artifact.source_relative_path {
        report.push_error(
            ArtifactAuditIssueKind::ProvenanceMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            cache_path,
            format!(
                "Artifact provenance sidecar for {} records source_relative_path {}, but lockfile requires {}",
                cache_path.display(),
                optional_path_label(provenance.source_relative_path.as_deref()),
                optional_path_label(artifact.source_relative_path.as_deref())
            ),
        );
    }
    if provenance.source_git != artifact.source_git {
        report.push_error(
            ArtifactAuditIssueKind::ProvenanceMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            cache_path,
            format!(
                "Artifact provenance sidecar for {} records source_git {:?}, but lockfile requires {:?}",
                cache_path.display(),
                provenance.source_git,
                artifact.source_git
            ),
        );
    }
    if provenance.source_build != artifact.source_build {
        report.push_error(
            ArtifactAuditIssueKind::ProvenanceMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            cache_path,
            format!(
                "Artifact provenance sidecar for {} records source_build {:?}, but lockfile requires {:?}",
                cache_path.display(),
                provenance.source_build,
                artifact.source_build
            ),
        );
    }
}

fn audit_original_source_artifact(
    report: &mut ArtifactAuditReport,
    artifact: &ArtifactLockEntry,
) -> eyre::Result<()> {
    if artifact.source != ArtifactSource::ExplicitSource {
        return Ok(());
    }

    let Some(original_path) = artifact.original_path.as_deref() else {
        report.push_error(
            ArtifactAuditIssueKind::OriginalSourceMissing,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            &artifact.cache_path,
            format!(
                "Explicit-source artifact {} has no original_path in the lockfile",
                artifact_label(artifact)
            ),
        );
        return Ok(());
    };

    if !original_path.is_file() {
        report.push_error(
            ArtifactAuditIssueKind::OriginalSourceMissing,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            original_path,
            format!(
                "Explicit-source artifact {} original source is missing: {}",
                artifact_label(artifact),
                original_path.display()
            ),
        );
        return Ok(());
    }

    let source_hash = ContentHash::from_path(original_path, artifact.hash.algorithm)?;
    if source_hash != artifact.hash {
        report.push_error(
            ArtifactAuditIssueKind::OriginalSourceHashMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            original_path,
            format!(
                "Explicit-source artifact {} original source has content hash {}, but lockfile requires {}",
                artifact_label(artifact),
                source_hash,
                artifact.hash
            ),
        );
    }

    let Some(locked_git) = &artifact.source_git else {
        report.push_warning(
            ArtifactAuditIssueKind::SourceGitMissing,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            original_path,
            format!(
                "Explicit-source artifact {} has no source_git provenance in the lockfile",
                artifact_label(artifact)
            ),
        );
        return Ok(());
    };
    let Some(current_git) = source_git_provenance(original_path) else {
        report.push_error(
            ArtifactAuditIssueKind::SourceGitMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            original_path,
            format!(
                "Explicit-source artifact {} source Git checkout could not be resolved from {}",
                artifact_label(artifact),
                original_path.display()
            ),
        );
        return Ok(());
    };
    if &current_git != locked_git {
        report.push_error(
            ArtifactAuditIssueKind::SourceGitMismatch,
            artifact.coordinate.clone(),
            Some(artifact.source.clone()),
            original_path,
            format!(
                "Explicit-source artifact {} source Git changed: lockfile branch={} commit={} dirty={} remote={}, current branch={} commit={} dirty={} remote={}",
                artifact_label(artifact),
                locked_git.branch,
                locked_git.commit,
                locked_git.dirty,
                locked_git.remote_url.as_deref().unwrap_or("<none>"),
                current_git.branch,
                current_git.commit,
                current_git.dirty,
                current_git.remote_url.as_deref().unwrap_or("<none>")
            ),
        );
    }

    Ok(())
}

pub(in crate::jar_build::engine) fn resolve_locked_artifact_path(
    path: &Path,
    minecraft_dir: &Path,
    common_cache_dir: &Path,
) -> PathBuf {
    // Frozen marker paths are host-independent; retain original lock bytes/hashes.
    if let Some(relative) = path.to_str().and_then(|text| {
        text.strip_prefix("$sfm-cache/")
            .or_else(|| text.strip_prefix("$sfm-cache\\"))
    }) {
        return common_cache_dir.join(relative.replace('\\', "/"));
    }
    if let Ok(relative) = path.strip_prefix(Path::new("$sfm-cache")) {
        return common_cache_dir.join(relative);
    }
    if path.is_absolute() {
        return path.to_path_buf();
    }
    minecraft_dir.join(path)
}

fn artifact_label(artifact: &ArtifactLockEntry) -> String {
    artifact
        .coordinate
        .clone()
        .unwrap_or_else(|| artifact.cache_path.display().to_string())
}

fn optional_path_label(path: Option<&Path>) -> String {
    path.map_or_else(|| "<none>".to_string(), |path| path.display().to_string())
}
