use super::Resolver;
use crate::jar_build::engine::ArtifactId;
use crate::jar_build::engine::ArtifactLockEntry;
use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::ArtifactPurpose;
use crate::jar_build::engine::ArtifactSource;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::download_to_path_overwrite_locked;
use crate::jar_build::engine::remote_exists;
use sfm_core::hash::ContentHash;
use std::path::Path;

impl Resolver {
    pub(in crate::jar_build::engine::resolve) fn remote_artifact(
        &self,
        id: &ArtifactId,
        coordinate: &MavenCoordinate,
        cache_path: &Path,
        required_for: &ArtifactPurpose,
        expected_hash: Option<&ContentHash>,
        attempted: &mut Vec<String>,
    ) -> eyre::Result<Option<ArtifactPlan>> {
        if let Some(artifact) = self.download_locked_remote_artifact(
            id,
            coordinate,
            cache_path,
            required_for,
            expected_hash,
            attempted,
        )? {
            return Ok(Some(artifact));
        }

        for repo in self.candidate_repositories(coordinate) {
            let _repo_span = tracing::debug_span!(
                "resolve_artifact_remote_candidate",
                repository = repo.name.as_str(),
                requires_existence_check = coordinate.group != "curse.maven",
            )
            .entered();
            self.cancellation_token.bail_if_cancelled()?;
            let url = Self::artifact_url(repo, coordinate);
            attempted.push(url.clone());
            tracing::debug!(
                target: "sfm_build::jar_build::engine::resolve",
                coordinate = %coordinate,
                repository = repo.name.as_str(),
                url = url.as_str(),
                "checking artifact remote"
            );
            let download_result = {
                let _span = tracing::debug_span!(
                    "resolve_artifact_remote_download",
                    refresh = self.refresh,
                    has_expected_hash = expected_hash.is_some(),
                )
                .entered();
                if coordinate.group == "curse.maven" {
                    download_to_path_overwrite_locked(
                        &self.cancellation_token,
                        &self.client,
                        &url,
                        cache_path,
                        self.refresh,
                        expected_hash,
                    )
                } else {
                    if !remote_exists(&self.cancellation_token, &self.client, &url)? {
                        continue;
                    }
                    download_to_path_overwrite_locked(
                        &self.cancellation_token,
                        &self.client,
                        &url,
                        cache_path,
                        self.refresh,
                        expected_hash,
                    )
                }
            };

            if let Err(error) = download_result {
                if self.cancellation_token.is_cancelled() {
                    return Err(error);
                }
                attempted.push(format!("{url} ({error:#})"));
                continue;
            }

            let artifact = Self::remote_artifact_plan(
                id,
                coordinate,
                repo,
                url,
                cache_path.to_path_buf(),
                required_for,
            )?;
            self.verify_locked_artifact(coordinate, &artifact)?;
            tracing::info!(
                target: "sfm_build::jar_build::engine::resolve",
                coordinate = %coordinate,
                repository = artifact.repository.as_deref(),
                cache_path = %artifact.cache_path.display(),
                hash = artifact.content_hash.as_ref().map(ToString::to_string),
                "artifact downloaded"
            );
            return Ok(Some(artifact));
        }
        Ok(None)
    }

    fn download_locked_remote_artifact(
        &self,
        id: &ArtifactId,
        coordinate: &MavenCoordinate,
        cache_path: &Path,
        required_for: &ArtifactPurpose,
        expected_hash: Option<&ContentHash>,
        attempted: &mut Vec<String>,
    ) -> eyre::Result<Option<ArtifactPlan>> {
        let Some(locked) = self.locked_remote_artifact(coordinate) else {
            return Ok(None);
        };
        let url = locked
            .url
            .as_deref()
            .ok_or_else(|| eyre::eyre!("Locked remote artifact has no URL: {coordinate}"))?;
        attempted.push(url.to_string());
        match download_to_path_overwrite_locked(
            &self.cancellation_token,
            &self.client,
            url,
            cache_path,
            self.refresh,
            expected_hash,
        ) {
            Ok(()) => {
                let artifact = Self::locked_remote_artifact_plan(
                    id,
                    coordinate,
                    locked,
                    cache_path.to_path_buf(),
                    required_for,
                )?;
                self.verify_locked_artifact(coordinate, &artifact)?;
                tracing::info!(
                    target: "sfm_build::jar_build::engine::resolve",
                    coordinate = %coordinate,
                    repository = artifact.repository.as_deref(),
                    cache_path = %artifact.cache_path.display(),
                    hash = artifact.content_hash.as_ref().map(ToString::to_string),
                    "artifact downloaded from locked URL"
                );
                Ok(Some(artifact))
            }
            Err(error) if self.cancellation_token.is_cancelled() => Err(error),
            Err(error) => {
                attempted.push(format!("{url} ({error:#})"));
                Ok(None)
            }
        }
    }

    fn locked_remote_artifact(&self, coordinate: &MavenCoordinate) -> Option<&ArtifactLockEntry> {
        let coordinate_text = coordinate.to_string();
        self.lockfile
            .as_ref()
            .or(self.materialization_lockfile.as_ref())?
            .artifacts
            .iter()
            .find(|artifact| {
                artifact.coordinate.as_deref() == Some(coordinate_text.as_str())
                    && matches!(
                        artifact.source,
                        ArtifactSource::RemoteMaven | ArtifactSource::RemoteHttp
                    )
                    && artifact.url.is_some()
                    && artifact.weak.is_none()
            })
    }
}
