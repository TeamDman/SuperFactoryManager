use super::Resolver;
use crate::jar_build;
use crate::jar_build::engine::ArtifactLockEntry;
use crate::jar_build::engine::MavenCoordinate;
use crate::source_projection;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

impl Resolver {
    fn producer_locked_artifact(&self, coordinate: &MavenCoordinate) -> Option<&ArtifactLockEntry> {
        let coordinate = coordinate.to_string();
        self.lockfile
            .as_ref()
            .or(self.materialization_lockfile.as_ref())?
            .artifacts
            .iter()
            .find(|entry| entry.coordinate.as_deref() == Some(coordinate.as_str()))
            .filter(|entry| {
                jar_build::source_build_receipt::required(
                    entry.coordinate.as_deref(),
                    entry.source_build.as_ref(),
                )
            })
    }

    pub(in crate::jar_build::engine::resolve) fn producer_cache_path(
        &self,
        coordinate: &MavenCoordinate,
    ) -> eyre::Result<Option<PathBuf>> {
        let Some(locked) = self.producer_locked_artifact(coordinate) else {
            return Ok(None);
        };
        let portable = locked.cache_path.to_string_lossy().replace('\\', "/");
        let relative = portable
            .strip_prefix("$sfm-cache/")
            .ok_or_else(|| eyre::eyre!("producer output requires a portable $sfm-cache path"))?;
        source_projection::checked_path::validate_relative_path(relative)?;
        let cache = self
            .cache_dir
            .parent()
            .ok_or_else(|| eyre::eyre!("producer cache has no toolchain root"))?;
        source_projection::checked_path::checked_directory(cache)?;
        // A missing locked producer output still has a reviewable path. Check
        // every existing component without creating it; the receipt/closure
        // preflight below decides whether any producer effect is permitted.
        let mut candidate = cache.to_path_buf();
        let parts = relative.split('/').collect::<Vec<_>>();
        let mut missing = false;
        for (index, part) in parts.iter().enumerate() {
            candidate.push(part);
            if missing {
                continue;
            }
            match fs::symlink_metadata(&candidate) {
                Ok(metadata) => eyre::ensure!(
                    !source_projection::checked_path::is_reparse(&metadata)
                        && if index + 1 == parts.len() {
                            metadata.is_file()
                        } else {
                            metadata.is_dir()
                        },
                    "producer output path contains a reparse point or wrong file type"
                ),
                Err(error) if error.kind() == ErrorKind::NotFound => missing = true,
                Err(error) => return Err(error.into()),
            }
        }
        if !missing {
            return Ok(Some(source_projection::checked_path::checked_file(
                cache, relative,
            )?));
        }
        Ok(Some(candidate))
    }

    /// Reuse the existing receipt-bound path and verification without cache effects.
    #[cfg(any(windows, target_os = "linux"))]
    pub(in crate::jar_build::engine) fn verified_producer_cache_path(
        &self,
        coordinate: &MavenCoordinate,
    ) -> eyre::Result<Option<PathBuf>> {
        let Some(path) = self.producer_cache_path(coordinate)? else {
            return Ok(None);
        };
        self.verify_producer_before_effects(coordinate, &path)?;
        Ok(Some(path))
    }

    pub(in crate::jar_build::engine::resolve) fn verify_producer_before_effects(
        &self,
        coordinate: &MavenCoordinate,
        artifact: &Path,
    ) -> eyre::Result<()> {
        let Some(locked) = self.producer_locked_artifact(coordinate) else {
            return Ok(());
        };
        eyre::ensure!(
            !self.refresh,
            "producer-pinned input cannot be refreshed implicitly; create and approve a new producer receipt separately"
        );
        let expected_path = self.producer_cache_path(coordinate)?.ok_or_else(|| {
            eyre::eyre!("Locked producer has no isolated output path: {coordinate}")
        })?;
        eyre::ensure!(
            artifact == expected_path,
            "producer output path differs from the locked isolated cache path"
        );
        let cache = self
            .cache_dir
            .parent()
            .ok_or_else(|| eyre::eyre!("producer cache has no toolchain root"))?;
        eyre::ensure!(
            locked.weak.is_none(),
            "producer-pinned input cannot use weak artifact substitution"
        );
        if artifact.is_file() {
            jar_build::source_build_receipt::verify(
                cache,
                artifact,
                locked.coordinate.as_deref(),
                locked.hash,
                locked.source_git.as_ref(),
                locked.source_build.as_ref(),
            )?;
        } else {
            eyre::ensure!(
                jar_build::source_build_receipt::verify_recipe_without_output(
                    cache,
                    artifact,
                    locked.coordinate.as_deref(),
                    locked.hash,
                    locked.source_git.as_ref(),
                    locked.source_build.as_ref(),
                )?,
                "missing producer output has no digest-bound recipe receipt"
            );
            eyre::bail!(
                "missing producer output for {coordinate}: external input closure is not sealed; refusing before output lock or Gradle execution. For an exact source-built JAR with its pinned producer receipt, run `dependency artifact import <dependency>/<component> --project-root <projection> --file <jar> --producer-receipt <receipt.json> --expected-sha256 <full-sha256>`. A published artifact requires its exact official acquisition route instead."
            );
        }
        Ok(())
    }
}
