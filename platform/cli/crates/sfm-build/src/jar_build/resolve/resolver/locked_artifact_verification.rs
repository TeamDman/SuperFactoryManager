use super::Resolver;
use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::validate_locked_artifact_content;
use eyre::Context as _;
use sfm_core::hash::ContentHash;

impl Resolver {
    pub(in crate::jar_build::engine::resolve) fn locked_artifact_hash(
        &self,
        coordinate: &MavenCoordinate,
    ) -> Option<&ContentHash> {
        let coordinate_text = coordinate.to_string();
        let locked = self
            .lockfile
            .as_ref()?
            .artifacts
            .iter()
            .find(|entry| entry.coordinate.as_deref() == Some(coordinate_text.as_str()))?;
        locked.weak.is_none().then_some(&locked.hash)
    }

    pub(in crate::jar_build::engine::resolve) fn verify_locked_artifact(
        &self,
        coordinate: &MavenCoordinate,
        artifact: &ArtifactPlan,
    ) -> eyre::Result<()> {
        self.verify_locked_artifact_with_actual_hash(coordinate, artifact, None)
    }

    pub(in crate::jar_build::engine::resolve) fn verify_locked_artifact_with_actual_hash(
        &self,
        coordinate: &MavenCoordinate,
        artifact: &ArtifactPlan,
        actual_hash: Option<ContentHash>,
    ) -> eyre::Result<()> {
        let Some(lockfile) = &self.lockfile else {
            return Ok(());
        };
        let coordinate_text = coordinate.to_string();
        let Some(locked) = lockfile
            .artifacts
            .iter()
            .find(|entry| entry.coordinate.as_deref() == Some(coordinate_text.as_str()))
        else {
            eyre::bail!(
                "Artifact {} is not present in {}. Run jar build --branch {} --refresh to update the lockfile intentionally.",
                coordinate_text,
                "sfm-toolchain.lock.json",
                lockfile.minecraft_version
            );
        };
        self.verify_producer_before_effects(coordinate, &artifact.cache_path)?;
        let actual_hash = match actual_hash {
            Some(actual_hash) if actual_hash.algorithm == locked.hash.algorithm => actual_hash,
            _ => ContentHash::from_path(&artifact.cache_path, locked.hash.algorithm)?,
        };
        validate_locked_artifact_content(&artifact.cache_path, locked, actual_hash)
            .wrap_err_with(|| format!("Failed to validate locked artifact {coordinate_text}"))?;
        Ok(())
    }
}
