use super::Resolver;
use crate::jar_build::engine::ArtifactId;
use crate::jar_build::engine::ArtifactLockEntry;
use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::ArtifactProvenance;
use crate::jar_build::engine::ArtifactPurpose;
use crate::jar_build::engine::ArtifactSource;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::SourceBuildCheckout;
use crate::jar_build::engine::SourceBuildSystem;
use crate::jar_build::engine::SourceGitProvenance;
use crate::jar_build::engine::acquire_artifact_path_lock_cancellable;
use crate::jar_build::engine::copy_file_to_path_checked_locked;
use crate::jar_build::engine::materialize_source_build;
use crate::jar_build::engine::source_build_output;
use crate::jar_build::engine::write_artifact_provenance;
use crate::source_cache::SourceCacheLayout;
use crate::source_cache::local_cache_path;
use crate::source_git::canonical_https_remote;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::path::Path;
use std::path::PathBuf;

impl Resolver {
    pub(in crate::jar_build::engine::resolve) fn source_build_fallback(
        &self,
        id: &ArtifactId,
        coordinate: &MavenCoordinate,
        cache_path: PathBuf,
        required_for: &ArtifactPurpose,
        expected_hash: Option<&ContentHash>,
    ) -> eyre::Result<Option<ArtifactPlan>> {
        self.cancellation_token.bail_if_cancelled()?;
        let Some(locked) = self.materializable_locked_artifact(coordinate) else {
            return Ok(None);
        };
        let Some(source_git) = &locked.source_git else {
            return Ok(None);
        };
        let Some(source_build) = &locked.source_build else {
            return Ok(None);
        };
        let Some(remote_url) = source_git.remote_url.as_deref() else {
            return Ok(None);
        };

        let (checkout_dir, portable_source_root, repository_dir) = self
            .source_build_checkout_paths(
                remote_url,
                &source_git.commit,
                &source_git.root,
                &source_build.build_system,
            )?;
        let _source_build_lock = acquire_artifact_path_lock_cancellable(
            self.cache_owner.as_deref(),
            &checkout_dir,
            &self.cancellation_token,
        )?;
        materialize_source_build(
            &self.host,
            &self.java_trust,
            &self.cancellation_token,
            SourceBuildCheckout {
                remote_url,
                commit: &source_git.commit,
                checkout_dir: &checkout_dir,
                repository_dir: &repository_dir,
            },
            coordinate,
            &self.cache_dir,
            source_build,
        )?;
        self.cancellation_token.bail_if_cancelled()?;
        let source_output = source_build_output::resolve(&checkout_dir, &source_build.output_path)?;
        if !source_output.is_file() {
            eyre::bail!(
                "Source build for {} completed but did not produce {}",
                coordinate,
                source_output.display()
            );
        }
        copy_file_to_path_checked_locked(&source_output, &cache_path, expected_hash)?;
        let hash = ContentHash::from_path(&cache_path, ContentHashAlgorithm::Blake3)?;
        let provenance = ArtifactProvenance {
            schema_version: 1,
            source: ArtifactSource::SourceBuild,
            coordinate: Some(coordinate.to_string()),
            repository: None,
            url: None,
            original_path: None,
            source_relative_path: Some(source_build.output_path.clone()),
            source_git: Some(SourceGitProvenance {
                root: portable_source_root,
                commit: source_git.commit.clone(),
                branch: source_git.branch.clone(),
                dirty: false,
                remote_url: Some(remote_url.to_string()),
            }),
            source_build: Some(source_build.clone()),
            hash,
        };
        write_artifact_provenance(&cache_path, &provenance)?;
        let artifact = ArtifactPlan {
            id: id.clone(),
            coordinate: Some(coordinate.to_string()),
            repository: provenance.repository.clone(),
            url: provenance.url.clone(),
            cache_path,
            content_hash: Some(hash),
            downloaded: false,
            required_for: required_for.clone(),
            provenance,
        };
        self.verify_locked_artifact(coordinate, &artifact)?;
        tracing::info!(
            target: "sfm_build::jar_build::engine::resolve",
            coordinate = %coordinate,
            cache_path = %artifact.cache_path.display(),
            remote = remote_url,
            commit = source_git.commit,
            tasks = ?source_build.tasks,
            "artifact materialized from source build"
        );
        Ok(Some(artifact))
    }

    pub(in crate::jar_build::engine::resolve) fn source_build_checkout_paths(
        &self,
        remote_url: &str,
        commit: &str,
        locked_root: &Path,
        build_system: &SourceBuildSystem,
    ) -> eyre::Result<(PathBuf, PathBuf, PathBuf)> {
        let remote_url = canonical_https_remote(remote_url)?;
        let common_cache_dir = self.cache_dir.parent().unwrap_or(&self.cache_dir);
        let key = SourceCacheLayout::git_checkout_key(&remote_url, commit);
        let repository = SourceCacheLayout::git(&remote_url, commit).repository;
        let repository_relative = repository.strip_prefix("$sfm-cache")?;
        let local_repository = local_cache_path(common_cache_dir, repository_relative)?;
        let checkout_relative = Path::new("source-builds-gix").join(&key);
        let portable = if locked_root.starts_with("$sfm-cache") {
            locked_root.to_path_buf()
        } else {
            Path::new("$sfm-cache").join(checkout_relative)
        };
        let checkout = if matches!(build_system, SourceBuildSystem::CargoCommand) {
            local_cache_path(
                self.host.source_build_root()?,
                &Path::new("sfm-source-builds").join(key),
            )?
        } else {
            local_cache_path(common_cache_dir, portable.strip_prefix("$sfm-cache")?)?
        };
        Ok((checkout, portable, local_repository))
    }

    fn materializable_locked_artifact(
        &self,
        coordinate: &MavenCoordinate,
    ) -> Option<&ArtifactLockEntry> {
        let coordinate_text = coordinate.to_string();
        self.materialization_lockfile
            .as_ref()?
            .artifacts
            .iter()
            .find(|artifact| {
                artifact.coordinate.as_deref() == Some(coordinate_text.as_str())
                    && artifact.source.can_be_materialized_from_source()
                    && artifact
                        .source_git
                        .as_ref()
                        .is_some_and(|source_git| source_git.remote_url.is_some())
                    && artifact.source_build.is_some()
            })
    }
}
