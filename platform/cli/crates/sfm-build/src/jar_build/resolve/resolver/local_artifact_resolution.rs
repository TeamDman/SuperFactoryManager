use super::super::explicit_artifact_source::find_explicit_source_artifact;
use super::super::local_cached_artifact::find_local_cached_artifact;
use super::Resolver;
use crate::jar_build::engine::ArtifactId;
use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::ArtifactPurpose;
use crate::jar_build::engine::MavenCoordinate;
use sfm_core::hash::ContentHash;
use std::path::PathBuf;

impl Resolver {
    pub(in crate::jar_build::engine::resolve) fn explicit_artifact_source_fallback(
        &self,
        id: &ArtifactId,
        coordinate: &MavenCoordinate,
        cache_path: PathBuf,
        required_for: &ArtifactPurpose,
        expected_hash: Option<&ContentHash>,
    ) -> eyre::Result<Option<ArtifactPlan>> {
        let Some(local_artifact) =
            find_explicit_source_artifact(coordinate, self.artifact_sources.as_ref())
        else {
            return Ok(None);
        };
        let artifact = Self::local_artifact_plan(
            id,
            coordinate,
            local_artifact,
            cache_path,
            required_for,
            expected_hash,
        )?;
        self.verify_locked_artifact(coordinate, &artifact)?;
        tracing::info!(
            target: "sfm_build::jar_build::engine::resolve",
            coordinate = %coordinate,
            cache_path = %artifact.cache_path.display(),
            source = ?artifact.provenance.source,
            original_path = artifact.provenance.original_path.as_ref().map(|path| path.display().to_string()),
            hash = artifact.content_hash.as_ref().map(ToString::to_string),
            "artifact copied from explicit artifact source"
        );
        Ok(Some(artifact))
    }

    pub(in crate::jar_build::engine::resolve) fn local_artifact_fallback(
        &self,
        id: &ArtifactId,
        coordinate: &MavenCoordinate,
        cache_path: PathBuf,
        required_for: &ArtifactPurpose,
        expected_hash: Option<&ContentHash>,
    ) -> eyre::Result<Option<ArtifactPlan>> {
        if !self.allow_local_artifact_cache {
            return Ok(None);
        }
        let Some(local_artifact) =
            find_local_cached_artifact(coordinate, self.host.local_cache_home())
        else {
            return Ok(None);
        };
        let artifact = Self::local_artifact_plan(
            id,
            coordinate,
            local_artifact,
            cache_path,
            required_for,
            expected_hash,
        )?;
        self.verify_locked_artifact(coordinate, &artifact)?;
        tracing::info!(
            target: "sfm_build::jar_build::engine::resolve",
            coordinate = %coordinate,
            cache_path = %artifact.cache_path.display(),
            source = ?artifact.provenance.source,
            hash = artifact.content_hash.as_ref().map(ToString::to_string),
            "artifact copied from local cache fallback"
        );
        Ok(Some(artifact))
    }
}
