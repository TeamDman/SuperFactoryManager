use super::artifact_provenance::artifact_provenance;
use super::artifact_provenance::read_artifact_provenance;
use crate::jar_build::ArtifactSource;
use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::resolve::maven_cache_path_for;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::hash::ContentHashAlgorithm;
use sfm_lockfile::ArtifactLockEntry;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn should_record_extra_cache_artifact(
    plan: &BuildPlan,
    path: &Path,
) -> eyre::Result<bool> {
    Ok(path.is_file()
        && path.starts_with(&plan.maven_cache_dir)
        && read_artifact_provenance(path)?.is_some())
}

pub(super) fn migrate_locked_artifact(
    plan: &BuildPlan,
    locked: &ArtifactLockEntry,
) -> eyre::Result<ArtifactLockEntry> {
    let Some(coordinate_text) = locked.coordinate.as_deref() else {
        return Ok(locked.clone());
    };
    let Ok(coordinate) = MavenCoordinate::parse(coordinate_text) else {
        return Ok(locked.clone());
    };
    let cache_path = maven_cache_path_for(&plan.maven_cache_dir, &coordinate);
    if !cache_path.is_file() {
        return Ok(locked.clone());
    }
    let legacy_actual_hash = ContentHash::from_path(&cache_path, locked.hash.algorithm)?;
    if legacy_actual_hash != locked.hash {
        return Ok(locked.clone());
    }
    let actual_hash = if locked.hash.algorithm == ContentHashAlgorithm::Blake3 {
        legacy_actual_hash
    } else {
        ContentHash::from_path(&cache_path, ContentHashAlgorithm::Blake3)?
    };
    let provenance = read_artifact_provenance(&cache_path)?.unwrap_or_else(|| {
        artifact_provenance(
            locked.source.clone(),
            locked.coordinate.clone(),
            locked.repository.clone(),
            locked.url.clone(),
            locked.original_path.clone(),
            locked.source_git.clone(),
            actual_hash,
        )
    });
    Ok(ArtifactLockEntry {
        coordinate: provenance.coordinate.or_else(|| locked.coordinate.clone()),
        source: provenance.source,
        repository: provenance.repository.or_else(|| locked.repository.clone()),
        url: provenance.url.or_else(|| locked.url.clone()),
        cache_path: portable_cache_path(plan, &cache_path),
        original_path: provenance
            .original_path
            .or_else(|| locked.original_path.clone()),
        source_relative_path: provenance
            .source_relative_path
            .or_else(|| locked.source_relative_path.clone()),
        source_git: provenance.source_git.or_else(|| locked.source_git.clone()),
        source_build: provenance
            .source_build
            .or_else(|| locked.source_build.clone()),
        hash: actual_hash,
        weak: locked.weak.clone(),
    })
}

pub(super) fn artifact_lock_entry_from_plan_artifact(
    plan: &BuildPlan,
    artifact: &ArtifactPlan,
) -> eyre::Result<ArtifactLockEntry> {
    let actual_hash = artifact_actual_hash(&artifact.cache_path, artifact.sha1.as_ref())?;
    let provenance_actual_hash = if artifact.cache_path.is_file()
        && artifact.provenance.hash.algorithm == actual_hash.algorithm
    {
        actual_hash
    } else {
        ContentHash::from_path(&artifact.cache_path, artifact.provenance.hash.algorithm)?
    };
    if provenance_actual_hash != artifact.provenance.hash {
        eyre::bail!(
            "Artifact provenance hash mismatch for {}: sidecar {}, actual {}",
            artifact.cache_path.display(),
            artifact.provenance.hash,
            provenance_actual_hash
        );
    }
    Ok(ArtifactLockEntry {
        coordinate: artifact
            .provenance
            .coordinate
            .clone()
            .or_else(|| artifact.coordinate.clone()),
        source: artifact.provenance.source.clone(),
        repository: artifact.provenance.repository.clone(),
        url: artifact.provenance.url.clone(),
        cache_path: portable_cache_path(plan, &artifact.cache_path),
        original_path: artifact.provenance.original_path.clone(),
        source_relative_path: artifact.provenance.source_relative_path.clone(),
        source_git: artifact.provenance.source_git.clone(),
        source_build: artifact.provenance.source_build.clone(),
        hash: actual_hash,
        weak: None,
    })
}

pub(super) fn artifact_lock_entry_from_cache_path(
    plan: &BuildPlan,
    path: &Path,
    fallback_coordinate: Option<&str>,
) -> eyre::Result<ArtifactLockEntry> {
    let actual_hash = ContentHash::from_path(path, ContentHashAlgorithm::Blake3)?;
    let provenance = read_artifact_provenance(path)?.unwrap_or_else(|| {
        artifact_provenance(
            ArtifactSource::ExistingSfmCacheUnknown,
            fallback_coordinate.map(str::to_string),
            None,
            None,
            None,
            None,
            actual_hash,
        )
    });
    let provenance_actual_hash = if provenance.hash.algorithm == ContentHashAlgorithm::Blake3 {
        actual_hash
    } else {
        ContentHash::from_path(path, provenance.hash.algorithm)?
    };
    if provenance_actual_hash != provenance.hash {
        eyre::bail!(
            "Artifact provenance hash mismatch for {}: sidecar {}, actual {}",
            path.display(),
            provenance.hash,
            provenance_actual_hash
        );
    }
    Ok(ArtifactLockEntry {
        coordinate: provenance.coordinate,
        source: provenance.source,
        repository: provenance.repository,
        url: provenance.url,
        cache_path: portable_cache_path(plan, path),
        original_path: provenance.original_path,
        source_relative_path: provenance.source_relative_path,
        source_git: provenance.source_git,
        source_build: provenance.source_build,
        hash: actual_hash,
        weak: None,
    })
}

fn artifact_actual_hash(
    path: &Path,
    planned_hash: Option<&ContentHash>,
) -> eyre::Result<ContentHash> {
    if path.is_file() {
        let actual_hash = ContentHash::from_path(path, ContentHashAlgorithm::Blake3)?;
        if let Some(planned_hash) = planned_hash {
            let planned_actual_hash = if planned_hash.algorithm == ContentHashAlgorithm::Blake3 {
                actual_hash
            } else {
                ContentHash::from_path(path, planned_hash.algorithm)?
            };
            if planned_actual_hash != *planned_hash {
                eyre::bail!(
                    "Artifact {} resolved with content hash {}, but the plan recorded {}",
                    path.display(),
                    planned_actual_hash,
                    planned_hash
                );
            }
        }
        return Ok(actual_hash);
    }
    planned_hash.copied().ok_or_else(|| {
        eyre::eyre!(
            "Artifact is missing and has no content hash: {}",
            path.display()
        )
    })
}

pub(super) fn push_artifact_lock_entry(
    artifacts: &mut Vec<ArtifactLockEntry>,
    entry: ArtifactLockEntry,
) {
    if let Some(existing) = artifacts
        .iter()
        .position(|artifact| artifact.same_locked_artifact(&entry))
    {
        let mut entry = entry;
        if entry.weak.is_none() {
            entry.weak.clone_from(&artifacts[existing].weak);
        }
        artifacts[existing] = entry;
        return;
    }
    artifacts.push(entry);
}

pub(in crate::jar_build::engine) fn portable_cache_path(plan: &BuildPlan, path: &Path) -> PathBuf {
    if let Ok(relative) = path.strip_prefix(&plan.common_cache_dir) {
        return PathBuf::from("$sfm-cache").join(relative);
    }
    relative_path(&plan.minecraft_dir, path)
}

fn relative_path(base: &Path, path: &Path) -> PathBuf {
    path.strip_prefix(base)
        .map_or_else(|_| path.to_path_buf(), Path::to_path_buf)
}
