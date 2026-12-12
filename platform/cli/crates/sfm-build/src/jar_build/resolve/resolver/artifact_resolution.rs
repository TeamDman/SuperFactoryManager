use super::Resolver;
use crate::jar_build::engine::ArtifactId;
use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::ArtifactPurpose;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::acquire_artifact_path_lock_cancellable;
use crate::jar_build::engine::acquire_artifact_path_read_lock_cancellable;
use crate::jar_build::engine::prepare_existing_artifact_for_reuse;
use eyre::Context as _;
use rayon::prelude::*;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::path::Path;
use tracing::instrument;

impl Resolver {
    #[instrument(target = "sfm_build::jar_build::engine::resolve", skip_all)]
    pub(in crate::jar_build::engine) fn resolve_artifacts(
        &self,
        values: impl IntoIterator<Item = (ArtifactId, MavenCoordinate, ArtifactPurpose)>,
    ) -> eyre::Result<Vec<ArtifactPlan>> {
        let values = values.into_iter().collect::<Vec<_>>();
        let _span = tracing::debug_span!(
            "resolve_artifacts_parallel",
            artifact_count = values.len(),
            workers = rayon::current_num_threads()
        )
        .entered();
        let resolved = values
            .par_iter()
            .map(|(id, coordinate, required_for)| {
                self.cancellation_token.bail_if_cancelled()?;
                self.resolve_artifact(id.clone(), coordinate, required_for.clone())
                    .wrap_err_with(|| format!("Failed to resolve core coordinate {coordinate}"))
            })
            .collect::<Vec<eyre::Result<_>>>();
        let result = resolved
            .into_iter()
            .collect::<eyre::Result<Vec<_>>>()
            .wrap_err("Failed to resolve core artifact");
        if let Some(cache) = &self.dev_stat_cache {
            cache.flush();
        }
        result
    }

    #[expect(
        clippy::too_many_lines,
        clippy::needless_pass_by_value,
        reason = "Artifact resolution is a linear fallback chain and owns ids/purposes at the API boundary."
    )]
    pub(in crate::jar_build::engine) fn resolve_artifact(
        &self,
        id: ArtifactId,
        coordinate: &MavenCoordinate,
        required_for: ArtifactPurpose,
    ) -> eyre::Result<ArtifactPlan> {
        self.cancellation_token.bail_if_cancelled()?;
        let _span = tracing::debug_span!(
            "resolve_artifact",
            id = %id,
            coordinate = %coordinate,
            required_for = %required_for,
        )
        .entered();
        let coordinate = {
            let _span = tracing::debug_span!(
                "resolve_artifact_coordinate",
                dynamic_version = coordinate.version.ends_with('+'),
                has_lockfile = self.lockfile.is_some(),
            )
            .entered();
            self.resolve_dynamic_coordinate(coordinate)?
        };
        self.cancellation_token.bail_if_cancelled()?;
        let cache_path = self
            .producer_cache_path(&coordinate)?
            .unwrap_or_else(|| self.cache_path_for(&coordinate));
        self.verify_producer_before_effects(&coordinate, &cache_path)?;
        let expected_hash = {
            let _span = tracing::debug_span!(
                "resolve_artifact_lock_lookup",
                has_lockfile = self.lockfile.is_some()
            )
            .entered();
            self.locked_artifact_hash(&coordinate).copied()
        };

        if let Some(artifact) = {
            let _span = tracing::debug_span!(
                "resolve_artifact_valid_cache",
                refresh = self.refresh,
                cache_exists = cache_path.is_file(),
                has_expected_hash = expected_hash.is_some(),
            )
            .entered();
            self.cached_artifact_if_valid(
                &id,
                &coordinate,
                &cache_path,
                &required_for,
                expected_hash.as_ref(),
            )?
        } {
            return Ok(artifact);
        }
        self.cancellation_token.bail_if_cancelled()?;

        let _cache_lock = {
            let _span = tracing::debug_span!(
                "resolve_artifact_prepare_cache",
                refresh = self.refresh,
                cache_exists = cache_path.is_file(),
                has_expected_hash = expected_hash.is_some(),
            )
            .entered();
            let cache_lock = acquire_artifact_path_lock_cancellable(
                self.cache_owner.as_deref(),
                &cache_path,
                &self.cancellation_token,
            )?;
            self.cancellation_token.bail_if_cancelled()?;
            prepare_existing_artifact_for_reuse(&cache_path, expected_hash.as_ref())?;

            if cache_path.is_file() && !self.refresh {
                let hash = ContentHash::from_path(&cache_path, ContentHashAlgorithm::Blake3)?;
                let artifact =
                    self.cached_artifact_plan(&id, &coordinate, cache_path, &required_for, hash)?;
                self.verify_locked_artifact(&coordinate, &artifact)?;
                tracing::debug!(
                    target: "sfm_build::jar_build::engine::resolve",
                    coordinate = %coordinate,
                    cache_path = %artifact.cache_path.display(),
                    hash = artifact.content_hash.as_ref().map(ToString::to_string),
                    "artifact cache hit"
                );
                return Ok(artifact);
            }
            cache_lock
        };

        let mut attempted = Vec::new();
        if let Some(artifact) = {
            let _span = tracing::debug_span!(
                "resolve_artifact_explicit_source",
                artifact_source_count = self.artifact_sources.len(),
                has_expected_hash = expected_hash.is_some(),
            )
            .entered();
            self.explicit_artifact_source_fallback(
                &id,
                &coordinate,
                cache_path.clone(),
                &required_for,
                expected_hash.as_ref(),
            )?
        } {
            return Ok(artifact);
        }
        self.cancellation_token.bail_if_cancelled()?;

        if let Some(artifact) = {
            let _span = tracing::debug_span!(
                "resolve_artifact_source_build",
                has_materialization_lockfile = self.materialization_lockfile.is_some(),
                has_expected_hash = expected_hash.is_some(),
            )
            .entered();
            self.source_build_fallback(
                &id,
                &coordinate,
                cache_path.clone(),
                &required_for,
                expected_hash.as_ref(),
            )?
        } {
            return Ok(artifact);
        }
        self.cancellation_token.bail_if_cancelled()?;

        if let Some(artifact) = {
            let _span = tracing::debug_span!(
                "resolve_artifact_remote",
                repository_candidates = self.candidate_repositories(&coordinate).len(),
                has_expected_hash = expected_hash.is_some(),
            )
            .entered();
            self.remote_artifact(
                &id,
                &coordinate,
                &cache_path,
                &required_for,
                expected_hash.as_ref(),
                &mut attempted,
            )?
        } {
            return Ok(artifact);
        }
        self.cancellation_token.bail_if_cancelled()?;

        if let Some(artifact) = {
            let _span = tracing::debug_span!(
                "resolve_artifact_local_cache",
                allow_local_artifact_cache = self.allow_local_artifact_cache,
                has_expected_hash = expected_hash.is_some(),
            )
            .entered();
            self.local_artifact_fallback(
                &id,
                &coordinate,
                cache_path,
                &required_for,
                expected_hash.as_ref(),
            )?
        } {
            return Ok(artifact);
        }

        eyre::bail!(
            "Could not resolve artifact {}. Tried:\n{}\nPass --artifact-source <path> to import from an explicit local project/Maven source, or pass --allow-local-artifact-cache to allow bootstrapping from local Maven-created .m2/Gradle caches.",
            coordinate,
            attempted.join("\n")
        );
    }

    fn cached_artifact_if_valid(
        &self,
        id: &ArtifactId,
        coordinate: &MavenCoordinate,
        cache_path: &Path,
        required_for: &ArtifactPurpose,
        expected_hash: Option<&ContentHash>,
    ) -> eyre::Result<Option<ArtifactPlan>> {
        if self.refresh || !cache_path.is_file() {
            return Ok(None);
        }

        let _cache_read_lock = acquire_artifact_path_read_lock_cancellable(
            self.cache_owner.as_deref(),
            cache_path,
            &self.cancellation_token,
        )?;
        let expected_actual_hash = match expected_hash {
            Some(expected_hash) => {
                let actual_hash = self.hash_cached_file(cache_path, expected_hash.algorithm)?;
                if actual_hash != *expected_hash {
                    return Ok(None);
                }
                Some(actual_hash)
            }
            None => None,
        };

        let hash = match expected_actual_hash {
            Some(actual_hash) if actual_hash.algorithm == ContentHashAlgorithm::Blake3 => {
                actual_hash
            }
            _ => self.hash_cached_file(cache_path, ContentHashAlgorithm::Blake3)?,
        };
        let artifact = self.cached_artifact_plan(
            id,
            coordinate,
            cache_path.to_path_buf(),
            required_for,
            hash,
        )?;
        self.verify_locked_artifact_with_actual_hash(coordinate, &artifact, expected_actual_hash)?;
        tracing::debug!(
            target: "sfm_build::jar_build::engine::resolve",
            coordinate = %coordinate,
            cache_path = %artifact.cache_path.display(),
            hash = artifact.content_hash.as_ref().map(ToString::to_string),
            "artifact cache hit"
        );
        Ok(Some(artifact))
    }

    fn hash_cached_file(
        &self,
        path: &Path,
        algorithm: ContentHashAlgorithm,
    ) -> eyre::Result<ContentHash> {
        if let Some(cache) = &self.dev_stat_cache {
            cache.hash_file(path, algorithm)
        } else {
            ContentHash::from_path(path, algorithm)
        }
    }
}
