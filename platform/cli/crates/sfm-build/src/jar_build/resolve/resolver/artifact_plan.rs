use super::super::local_cached_artifact::LocalCachedArtifact;
use super::Resolver;
use crate::jar_build::engine::ArtifactId;
use crate::jar_build::engine::ArtifactLockEntry;
use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::ArtifactProvenance;
use crate::jar_build::engine::ArtifactPurpose;
use crate::jar_build::engine::ArtifactSource;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::Repository;
use crate::jar_build::engine::artifact_provenance;
use crate::jar_build::engine::artifact_provenance_path;
use crate::jar_build::engine::copy_file_to_path_checked_locked;
use crate::jar_build::engine::read_artifact_provenance;
use crate::jar_build::engine::source_git_provenance;
use crate::jar_build::engine::write_artifact_provenance;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::path::PathBuf;
use tracing::instrument;

impl Resolver {
    #[instrument(
        target = "sfm_build::jar_build::engine::resolve",
        level = "debug",
        skip_all
    )]
    pub(in crate::jar_build::engine) fn cached_artifact_plan(
        &self,
        id: &ArtifactId,
        coordinate: &MavenCoordinate,
        cache_path: PathBuf,
        required_for: &ArtifactPurpose,
        hash: ContentHash,
    ) -> eyre::Result<ArtifactPlan> {
        self.verify_producer_before_effects(coordinate, &cache_path)?;
        let locked_provenance = self.locked_artifact_provenance(coordinate, hash);
        let provenance = if let Some(locked_provenance) = locked_provenance {
            if self.dev_stat_cache.is_some() && artifact_provenance_path(&cache_path)?.is_file() {
                locked_provenance
            } else {
                let cached_provenance = read_artifact_provenance(&cache_path)?;
                if cached_provenance.as_ref() != Some(&locked_provenance) {
                    write_artifact_provenance(&cache_path, &locked_provenance)?;
                }
                locked_provenance
            }
        } else {
            let cached_provenance = read_artifact_provenance(&cache_path)?;
            match cached_provenance {
                Some(provenance) if provenance.hash == hash => provenance,
                _ => {
                    let provenance = artifact_provenance(
                        ArtifactSource::ExistingSfmCacheUnknown,
                        Some(coordinate.to_string()),
                        None,
                        None,
                        None,
                        None,
                        hash,
                    );
                    write_artifact_provenance(&cache_path, &provenance)?;
                    provenance
                }
            }
        };
        Ok(ArtifactPlan {
            id: id.clone(),
            coordinate: Some(coordinate.to_string()),
            repository: provenance.repository.clone(),
            url: provenance.url.clone(),
            content_hash: Some(hash),
            cache_path,
            downloaded: false,
            required_for: required_for.clone(),
            provenance,
        })
    }

    fn locked_artifact_provenance(
        &self,
        coordinate: &MavenCoordinate,
        hash: ContentHash,
    ) -> Option<ArtifactProvenance> {
        let coordinate_text = coordinate.to_string();
        let locked = self.lockfile.as_ref()?.artifacts.iter().find(|entry| {
            entry.coordinate.as_deref() == Some(coordinate_text.as_str()) && entry.hash == hash
        })?;
        Some(ArtifactProvenance {
            schema_version: 1,
            source: locked.source.clone(),
            coordinate: locked.coordinate.clone().or(Some(coordinate_text)),
            repository: locked.repository.clone(),
            url: locked.url.clone(),
            original_path: locked.original_path.clone(),
            source_relative_path: locked.source_relative_path.clone().or_else(|| {
                locked
                    .source_build
                    .as_ref()
                    .map(|source_build| source_build.output_path.clone())
            }),
            source_git: locked.source_git.clone(),
            source_build: locked.source_build.clone(),
            hash,
        })
    }

    pub(in crate::jar_build::engine::resolve) fn remote_artifact_plan(
        id: &ArtifactId,
        coordinate: &MavenCoordinate,
        repo: &Repository,
        url: String,
        cache_path: PathBuf,
        required_for: &ArtifactPurpose,
    ) -> eyre::Result<ArtifactPlan> {
        let hash = ContentHash::from_path(&cache_path, ContentHashAlgorithm::Blake3)?;
        let provenance = artifact_provenance(
            ArtifactSource::RemoteMaven,
            Some(coordinate.to_string()),
            Some(repo.name.clone()),
            Some(url.clone()),
            None,
            None,
            hash,
        );
        write_artifact_provenance(&cache_path, &provenance)?;
        Ok(ArtifactPlan {
            id: id.clone(),
            coordinate: Some(coordinate.to_string()),
            repository: Some(repo.name.clone()),
            url: Some(url),
            content_hash: Some(hash),
            cache_path,
            downloaded: true,
            required_for: required_for.clone(),
            provenance,
        })
    }

    pub(in crate::jar_build::engine::resolve) fn locked_remote_artifact_plan(
        id: &ArtifactId,
        coordinate: &MavenCoordinate,
        locked: &ArtifactLockEntry,
        cache_path: PathBuf,
        required_for: &ArtifactPurpose,
    ) -> eyre::Result<ArtifactPlan> {
        let hash = ContentHash::from_path(&cache_path, ContentHashAlgorithm::Blake3)?;
        let provenance = ArtifactProvenance {
            schema_version: 1,
            source: locked.source.clone(),
            coordinate: locked
                .coordinate
                .clone()
                .or_else(|| Some(coordinate.to_string())),
            repository: locked.repository.clone(),
            url: locked.url.clone(),
            original_path: locked.original_path.clone(),
            source_relative_path: locked.source_relative_path.clone(),
            source_git: locked.source_git.clone(),
            source_build: locked.source_build.clone(),
            hash,
        };
        write_artifact_provenance(&cache_path, &provenance)?;
        Ok(ArtifactPlan {
            id: id.clone(),
            coordinate: Some(coordinate.to_string()),
            repository: provenance.repository.clone(),
            url: provenance.url.clone(),
            content_hash: Some(hash),
            cache_path,
            downloaded: true,
            required_for: required_for.clone(),
            provenance,
        })
    }

    pub(in crate::jar_build::engine::resolve) fn local_artifact_plan(
        id: &ArtifactId,
        coordinate: &MavenCoordinate,
        local_artifact: LocalCachedArtifact,
        cache_path: PathBuf,
        required_for: &ArtifactPurpose,
        expected_hash: Option<&ContentHash>,
    ) -> eyre::Result<ArtifactPlan> {
        copy_file_to_path_checked_locked(&local_artifact.path, &cache_path, expected_hash)?;
        let hash = ContentHash::from_path(&cache_path, ContentHashAlgorithm::Blake3)?;
        let source_git = if local_artifact.source == ArtifactSource::ExplicitSource {
            source_git_provenance(&local_artifact.path)
        } else {
            None
        };
        let provenance = artifact_provenance(
            local_artifact.source,
            Some(coordinate.to_string()),
            Some(local_artifact.repository.clone()),
            None,
            Some(local_artifact.path.clone()),
            source_git,
            hash,
        );
        write_artifact_provenance(&cache_path, &provenance)?;
        Ok(ArtifactPlan {
            id: id.clone(),
            coordinate: Some(coordinate.to_string()),
            repository: Some(local_artifact.repository),
            url: Some(local_artifact.path.display().to_string()),
            content_hash: Some(hash),
            cache_path,
            downloaded: false,
            required_for: required_for.clone(),
            provenance,
        })
    }
}
