//! Artifact resolution with an opt-in exact released-input boundary.
//!
//! Legacy constructors retain existing behavior. Named native planner and
//! external-tool integration remain separate gates, not implied by this API.

use super::ArtifactId;
use super::ArtifactLockEntry;
use super::ArtifactLockfile;
use super::ArtifactPlan;
use super::ArtifactProvenance;
use super::ArtifactPurpose;
use super::ArtifactSource;
use super::DependencyPlan;
use super::DependencySource;
use super::MavenCoordinate;
use super::Repository;
use super::SourceBuildCheckout;
use super::SourceBuildSystem;
use super::SourceGitProvenance;
use super::acquire_artifact_path_lock_cancellable;
use super::acquire_artifact_path_read_lock_cancellable;
use super::artifact_provenance;
use super::compare_version_text;
use super::copy_file_to_path_checked_locked;
use super::download_text_optional;
use super::download_to_path_overwrite_locked;
use super::materialize_source_build;
use super::parse_maven_versions;
use super::prepare_existing_artifact_for_reuse;
use super::read_artifact_provenance;
use super::remote_exists;
use super::source_git_provenance;
use super::write_artifact_provenance;
use crate::cancellation::CancellationToken;
use crate::jar_build;
use crate::jar_build::JavaTrustConfig;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::source_cache::SourceCacheLayout;
use crate::source_cache::local_cache_path;
use crate::source_git::canonical_https_remote;
use crate::source_projection;
use crate::toolchain_lockfile_schema;
use eyre::Context;
use rayon::prelude::*;
use reqwest::blocking::Client;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::instrument;

#[cfg(test)]
mod immutable_catalog_tests {
    use super::*;

    #[test]
    fn unknown_catalog_artifacts_are_refused_before_cache_or_network() -> eyre::Result<()> {
        let temp = tempfile::tempdir()?;
        let cache = temp.path().join("must-not-create");
        let lock = ArtifactLockfile {
            neoform: None,
            schema_version: 1,
            minecraft_version: "1.19.2".to_owned(),
            maven_cache_dir: cache.clone(),
            allow_local_artifact_cache: false,
            repositories: Vec::new(),
            dependencies: Vec::new(),
            artifacts: Vec::new(),
        };
        let resolver = Resolver::new(
            cache.clone(),
            Vec::new(),
            false,
            false,
            Vec::new(),
            Some(lock),
            None,
            CancellationToken::new(),
        )?
        .require_immutable_catalog()?;
        let coordinate = MavenCoordinate::parse("invalid.example:absent:1")?;
        let error = resolver
            .resolve_artifact(
                ArtifactId::from("proof"),
                &coordinate,
                ArtifactPurpose::from("refusal proof"),
            )
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("absent from the captured profile lock"),
            "{error}"
        );
        assert!(!cache.exists());
        drop(
            Resolver::new(
                cache,
                Vec::new(),
                false,
                false,
                Vec::new(),
                None,
                None,
                CancellationToken::new(),
            )?
            .require_immutable_catalog()
            .unwrap_err(),
        );
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub(super) struct Resolver {
    pub(super) client: Client,
    host: MinecraftToolchainEnvironment,
    java_trust: JavaTrustConfig,
    cache_owner: Option<Arc<super::native_cache_root::NativeCacheRoot>>,
    cache_dir: PathBuf,
    repositories: Arc<[Repository]>,
    refresh: bool,
    allow_local_artifact_cache: bool,
    artifact_sources: Arc<[PathBuf]>,
    lockfile: Option<Arc<ArtifactLockfile>>,
    materialization_lockfile: Option<Arc<ArtifactLockfile>>,
    immutable_catalog: bool,
    pub(super) cancellation_token: CancellationToken,
}

impl Resolver {
    #[expect(
        clippy::too_many_arguments,
        reason = "Resolver construction mirrors the normalized planner state it owns."
    )]
    #[tracing::instrument(
        name = "resolver_new",
        level = "debug",
        skip_all,
        fields(
            cache_dir = %cache_dir.display(),
            repository_count = repositories.len(),
            refresh,
            allow_local_artifact_cache,
            artifact_source_count = artifact_sources.len(),
            has_lockfile = lockfile.is_some(),
        )
    )]
    pub(super) fn new(
        cache_dir: PathBuf,
        repositories: Vec<Repository>,
        refresh: bool,
        allow_local_artifact_cache: bool,
        artifact_sources: Vec<PathBuf>,
        lockfile: Option<ArtifactLockfile>,
        materialization_lockfile: Option<ArtifactLockfile>,
        cancellation_token: CancellationToken,
    ) -> eyre::Result<Self> {
        cancellation_token.bail_if_cancelled()?;
        let client = Client::builder()
            .user_agent("sfm-propagate-changes/no-gradle-toolchain")
            .build()
            .wrap_err("Failed to create HTTP client")?;

        Ok(Self {
            cache_owner: None,
            host: MinecraftToolchainEnvironment::default(),
            java_trust: JavaTrustConfig::default(),
            client,
            cache_dir,
            repositories: Arc::from(repositories),
            refresh,
            allow_local_artifact_cache,
            artifact_sources: Arc::from(artifact_sources),
            lockfile: lockfile.map(Arc::new),
            materialization_lockfile: materialization_lockfile.map(Arc::new),
            immutable_catalog: false,
            cancellation_token,
        })
    }

    pub(super) fn with_cache_owner(
        mut self,
        owner: Option<Arc<super::native_cache_root::NativeCacheRoot>>,
    ) -> Self {
        self.cache_owner = owner;
        self
    }

    pub(super) fn with_build_environment(
        mut self,
        host: &MinecraftToolchainEnvironment,
        trust: &JavaTrustConfig,
    ) -> Self {
        self.host = host.clone();
        self.java_trust = trust.clone();
        self
    }

    pub(super) fn require_immutable_catalog(mut self) -> eyre::Result<Self> {
        eyre::ensure!(
            self.lockfile.is_some()
                && !self.refresh
                && !self.allow_local_artifact_cache
                && self.artifact_sources.is_empty(),
            "catalog resolver requires immutable locked inputs"
        );
        self.immutable_catalog = true;
        Ok(self)
    }

    fn validate_catalog_coordinate(&self, coordinate: &MavenCoordinate) -> eyre::Result<()> {
        if self.immutable_catalog {
            let notation = coordinate.to_string();
            eyre::ensure!(
                self.lockfile.as_ref().is_some_and(|lock| lock
                    .artifacts
                    .iter()
                    .any(|artifact| artifact.coordinate.as_deref() == Some(notation.as_str()))),
                "catalog artifact is absent from the captured profile lock: {notation}"
            );
        }
        Ok(())
    }

    #[instrument(skip_all)]
    pub(super) fn resolve_artifacts(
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
        resolved
            .into_iter()
            .collect::<eyre::Result<Vec<_>>>()
            .wrap_err("Failed to resolve core artifact")
    }

    #[expect(
        clippy::too_many_lines,
        clippy::needless_pass_by_value,
        reason = "Artifact resolution is a linear fallback chain and owns ids/purposes at the API boundary."
    )]
    pub(super) fn resolve_artifact(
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

    fn source_build_fallback(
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
        let source_output =
            super::source_build_output::resolve(&checkout_dir, &source_build.output_path)?;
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
            coordinate = %coordinate,
            cache_path = %artifact.cache_path.display(),
            remote = remote_url,
            commit = source_git.commit,
            tasks = ?source_build.tasks,
            "artifact materialized from source build"
        );
        Ok(Some(artifact))
    }

    fn source_build_checkout_paths(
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

    fn remote_artifact(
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

    fn explicit_artifact_source_fallback(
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
            coordinate = %coordinate,
            cache_path = %artifact.cache_path.display(),
            source = ?artifact.provenance.source,
            original_path = artifact.provenance.original_path.as_ref().map(|path| path.display().to_string()),
            hash = artifact.content_hash.as_ref().map(ToString::to_string),
            "artifact copied from explicit artifact source"
        );
        Ok(Some(artifact))
    }

    fn local_artifact_fallback(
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
            coordinate = %coordinate,
            cache_path = %artifact.cache_path.display(),
            source = ?artifact.provenance.source,
            hash = artifact.content_hash.as_ref().map(ToString::to_string),
            "artifact copied from local cache fallback"
        );
        Ok(Some(artifact))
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
                let actual_hash = ContentHash::from_path(cache_path, expected_hash.algorithm)?;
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
            _ => ContentHash::from_path(cache_path, ContentHashAlgorithm::Blake3)?,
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
            coordinate = %coordinate,
            cache_path = %artifact.cache_path.display(),
            hash = artifact.content_hash.as_ref().map(ToString::to_string),
            "artifact cache hit"
        );
        Ok(Some(artifact))
    }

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

    fn producer_cache_path(&self, coordinate: &MavenCoordinate) -> eyre::Result<Option<PathBuf>> {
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
    pub(super) fn verified_producer_cache_path(
        &self,
        coordinate: &MavenCoordinate,
    ) -> eyre::Result<Option<PathBuf>> {
        let Some(path) = self.producer_cache_path(coordinate)? else {
            return Ok(None);
        };
        self.verify_producer_before_effects(coordinate, &path)?;
        Ok(Some(path))
    }

    fn verify_producer_before_effects(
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

    fn locked_artifact_hash(&self, coordinate: &MavenCoordinate) -> Option<&ContentHash> {
        let coordinate_text = coordinate.to_string();
        let locked = self
            .lockfile
            .as_ref()?
            .artifacts
            .iter()
            .find(|entry| entry.coordinate.as_deref() == Some(coordinate_text.as_str()))?;
        locked.weak.is_none().then_some(&locked.hash)
    }

    fn verify_locked_artifact(
        &self,
        coordinate: &MavenCoordinate,
        artifact: &ArtifactPlan,
    ) -> eyre::Result<()> {
        self.verify_locked_artifact_with_actual_hash(coordinate, artifact, None)
    }

    fn verify_locked_artifact_with_actual_hash(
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
        super::validate_locked_artifact_content(&artifact.cache_path, locked, actual_hash)
            .wrap_err_with(|| format!("Failed to validate locked artifact {coordinate_text}"))?;
        Ok(())
    }

    #[instrument(level = "debug", skip_all)]
    pub(super) fn cached_artifact_plan(
        &self,
        id: &ArtifactId,
        coordinate: &MavenCoordinate,
        cache_path: PathBuf,
        required_for: &ArtifactPurpose,
        hash: ContentHash,
    ) -> eyre::Result<ArtifactPlan> {
        self.verify_producer_before_effects(coordinate, &cache_path)?;
        let cached_provenance = read_artifact_provenance(&cache_path)?;
        let provenance =
            if let Some(locked_provenance) = self.locked_artifact_provenance(coordinate, hash) {
                if cached_provenance.as_ref() != Some(&locked_provenance) {
                    write_artifact_provenance(&cache_path, &locked_provenance)?;
                }
                locked_provenance
            } else {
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

    fn remote_artifact_plan(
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

    fn locked_remote_artifact_plan(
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

    fn local_artifact_plan(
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

    pub(super) fn resolve_dependencies(
        &self,
        items: impl IntoIterator<Item = (String, MavenCoordinate)>,
    ) -> eyre::Result<Vec<DependencyPlan>> {
        let items = items.into_iter().collect::<Vec<_>>();
        let _span = tracing::debug_span!(
            "resolve_dependencies_parallel",
            dependency_count = items.len(),
            workers = rayon::current_num_threads()
        )
        .entered();
        let resolved = items
            .par_iter()
            .map(|(configuration, coordinate)| {
                self.cancellation_token.bail_if_cancelled()?;
                self.resolve_dependency(configuration, coordinate)
                    .wrap_err_with(|| {
                        format!("Failed to resolve dependency {configuration} {coordinate}")
                    })
            })
            .collect::<Vec<eyre::Result<_>>>();
        resolved
            .into_iter()
            .collect::<eyre::Result<Vec<_>>>()
            .wrap_err("Failed to resolve dependency")
    }

    pub(super) fn resolve_dependency(
        &self,
        configuration: &str,
        coordinate: &MavenCoordinate,
    ) -> eyre::Result<DependencyPlan> {
        self.cancellation_token.bail_if_cancelled()?;
        let dynamic_version = coordinate.version.ends_with('+');
        let resolved = self.resolve_dynamic_coordinate(coordinate)?;
        self.cancellation_token.bail_if_cancelled()?;
        let source = if resolved.group == "curse.maven" {
            DependencySource::CurseMaven
        } else {
            DependencySource::Maven
        };
        let artifact = self.resolve_artifact(
            ArtifactId::from(format!("dependency:{configuration}:{resolved}")),
            &resolved,
            ArtifactPurpose::from(configuration),
        )?;

        Ok(DependencyPlan {
            configuration: configuration.to_string(),
            bundle: None,
            artifact_treatment: toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::Plain,
            data_run_policy: toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Include,
            notation: coordinate.to_string(),
            resolved_notation: resolved.to_string(),
            source,
            cache_path: artifact.cache_path,
            url: artifact.url,
            dynamic_version,
        })
    }

    fn resolve_dynamic_coordinate(
        &self,
        coordinate: &MavenCoordinate,
    ) -> eyre::Result<MavenCoordinate> {
        self.cancellation_token.bail_if_cancelled()?;
        if !coordinate.version.ends_with('+') {
            self.validate_catalog_coordinate(coordinate)?;
            return Ok(coordinate.clone());
        }

        if let Some(lockfile) = &self.lockfile {
            let notation = coordinate.to_string();
            let Some(locked) = lockfile
                .dependencies
                .iter()
                .find(|dependency| dependency.notation == notation)
            else {
                eyre::bail!(
                    "Dynamic dependency {} is not present in sfm-toolchain.lock.json. Run jar build --branch {} --refresh to update the lockfile intentionally.",
                    notation,
                    lockfile.minecraft_version
                );
            };
            let resolved = MavenCoordinate::parse(&locked.resolved_notation)?;
            if resolved.version.ends_with('+') {
                eyre::bail!(
                    "sfm-toolchain.lock.json resolved {} to dynamic version {}; refresh the lockfile.",
                    notation,
                    locked.resolved_notation
                );
            }
            self.validate_catalog_coordinate(&resolved)?;
            return Ok(resolved);
        }

        let prefix = coordinate.version.trim_end_matches('+');
        let mut candidates = Vec::new();

        for repo in self.candidate_repositories(coordinate) {
            self.cancellation_token.bail_if_cancelled()?;
            let metadata_url = Self::maven_metadata_url(repo, coordinate);
            let metadata =
                match download_text_optional(&self.cancellation_token, &self.client, &metadata_url)
                {
                    Ok(metadata) => metadata,
                    Err(error) if self.cancellation_token.is_cancelled() => return Err(error),
                    Err(_) => continue,
                };

            self.cancellation_token.bail_if_cancelled()?;

            candidates.extend(
                parse_maven_versions(&metadata)
                    .into_iter()
                    .filter(|version| version.starts_with(prefix)),
            );
        }

        candidates.sort_by(|left, right| compare_version_text(left, right));
        candidates.dedup();

        let Some(version) = candidates.pop() else {
            eyre::bail!(
                "No Maven metadata version matched {} for {}:{}",
                coordinate.version,
                coordinate.group,
                coordinate.artifact
            );
        };

        Ok(MavenCoordinate {
            version,
            ..coordinate.clone()
        })
    }

    pub(super) fn candidate_repositories(&self, coordinate: &MavenCoordinate) -> Vec<&Repository> {
        let preferred_ids: &[&str] = if coordinate.group == "curse.maven" {
            &["cursemaven"]
        } else if coordinate.group == "com.teamcofh" {
            &["thermal"]
        } else if coordinate.group == "mezz.jei" {
            &["blamejared", "jei"]
        } else if coordinate.group == "org.parchmentmc.data" {
            &["parchment"]
        } else if coordinate.group == "org.spongepowered" {
            &["sponge", "maven-central"]
        } else if coordinate.group == "org.squiddev" {
            &["squiddev"]
        } else if coordinate.group == "net.minecraftforge" || coordinate.group == "de.oceanlabs.mcp"
        {
            &["forge"]
        } else if coordinate.group == "net.neoforged" {
            &["neoforged"]
        } else if coordinate.group.starts_with("org.")
            || coordinate.group.starts_with("com.github.")
            || coordinate.group.starts_with("junit")
        {
            &["maven-central"]
        } else {
            &[]
        };

        let mut selected = Vec::new();
        for id in preferred_ids {
            if let Some(repo) = self.repositories.iter().find(|repo| repo.name == *id) {
                selected.push(repo);
            }
        }

        if selected.is_empty() {
            selected.extend(self.repositories.iter());
        }

        selected
    }

    pub(super) fn cache_path_for(&self, coordinate: &MavenCoordinate) -> PathBuf {
        maven_cache_path_for(&self.cache_dir, coordinate)
    }

    fn artifact_url(repo: &Repository, coordinate: &MavenCoordinate) -> String {
        format!(
            "{}/{}/{}/{}/{}",
            repo.url.trim_end_matches('/'),
            coordinate.group.replace('.', "/"),
            coordinate.artifact,
            coordinate.version,
            coordinate.file_name()
        )
    }

    fn maven_metadata_url(repo: &Repository, coordinate: &MavenCoordinate) -> String {
        format!(
            "{}/{}/{}/maven-metadata.xml",
            repo.url.trim_end_matches('/'),
            coordinate.group.replace('.', "/"),
            coordinate.artifact
        )
    }

    pub(super) fn resolve_pom_runtime_dependencies(
        &self,
        coordinate: &MavenCoordinate,
    ) -> eyre::Result<Vec<MavenCoordinate>> {
        self.pom_runtime_dependencies(coordinate, |pom| self.read_pinned_pom(pom))
    }
    pub(super) fn resolve_pom_runtime_dependencies_export(
        &self,
        coordinate: &MavenCoordinate,
        trace: &mut super::maven_metadata_trace::MavenMetadataTrace,
    ) -> eyre::Result<Vec<MavenCoordinate>> {
        self.pom_runtime_dependencies(coordinate, |pom| {
            self.read_pinned_pom_traced(pom, Some(&mut *trace))
        })
    }
    fn pom_runtime_dependencies(
        &self,
        coordinate: &MavenCoordinate,
        read: impl FnMut(&MavenCoordinate) -> eyre::Result<String>,
    ) -> eyre::Result<Vec<MavenCoordinate>> {
        self.cancellation_token.bail_if_cancelled()?;
        let coordinate_text = coordinate.to_string();
        if let Some(entry) = self
            .lockfile
            .as_ref()
            .and_then(|lock| {
                lock.artifacts
                    .iter()
                    .find(|entry| entry.coordinate.as_deref() == Some(coordinate_text.as_str()))
            })
            .filter(|entry| entry.source == ArtifactSource::SourceBuild)
        {
            let path = maven_cache_path_for(&self.cache_dir, coordinate);
            let _guard = acquire_artifact_path_read_lock_cancellable(
                self.cache_owner.as_deref(),
                &path,
                &self.cancellation_token,
            )?;
            let raw = bounded_regular_read(&path, &self.cache_dir, 64 * 1024 * 1024)
                .wrap_err_with(|| format!("source-built dependency {coordinate} requires its exact cached artifact at {}", path.display()))?;
            let actual = ContentHash::from_bytes(&raw, entry.hash.algorithm);
            eyre::ensure!(
                actual == entry.hash,
                "source-built dependency {coordinate} hash mismatch: actual {actual}, locked {}",
                entry.hash
            );
            tracing::debug!(coordinate = %coordinate, "Verified locked source-built dependency with empty POM closure");
            return Ok(Vec::new());
        }

        if coordinate.group == "curse.maven"
            || coordinate.classifier.is_some()
            || coordinate.extension != "jar"
        {
            return Ok(Vec::new());
        }

        super::maven_pom_model::runtime_dependencies(coordinate, read)
    }
}

pub(super) fn maven_cache_path_for(cache_dir: &Path, coordinate: &MavenCoordinate) -> PathBuf {
    let mut path = cache_dir.to_path_buf();
    for segment in coordinate.group.split('.') {
        path.push(segment);
    }
    path.join(&coordinate.artifact)
        .join(&coordinate.version)
        .join(coordinate.file_name())
}

#[derive(Debug)]
struct LocalCachedArtifact {
    path: PathBuf,
    source: ArtifactSource,
    repository: String,
}

fn find_explicit_source_artifact(
    coordinate: &MavenCoordinate,
    artifact_sources: &[PathBuf],
) -> Option<LocalCachedArtifact> {
    artifact_sources.iter().find_map(|artifact_source| {
        explicit_artifact_source_candidates(artifact_source, coordinate)
            .into_iter()
            .find(|candidate| candidate.is_file())
            .map(|path| LocalCachedArtifact {
                path,
                source: ArtifactSource::ExplicitSource,
                repository: "explicit-artifact-source".to_string(),
            })
    })
}

fn explicit_artifact_source_candidates(
    artifact_source: &Path,
    coordinate: &MavenCoordinate,
) -> Vec<PathBuf> {
    let file_name = coordinate.file_name();
    if artifact_source.is_file() {
        return artifact_source
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| *name == file_name)
            .map_or_else(Vec::new, |_| vec![artifact_source.to_path_buf()]);
    }

    let maven_relative = PathBuf::from(coordinate.group.replace('.', "/"))
        .join(&coordinate.artifact)
        .join(&coordinate.version)
        .join(&file_name);
    vec![
        artifact_source.join(maven_relative),
        artifact_source.join(&file_name),
        artifact_source.join("build").join("libs").join(file_name),
    ]
}

fn find_local_cached_artifact(
    coordinate: &MavenCoordinate,
    home: Option<&Path>,
) -> Option<LocalCachedArtifact> {
    let relative = PathBuf::from(coordinate.group.replace('.', "/"))
        .join(&coordinate.artifact)
        .join(&coordinate.version)
        .join(coordinate.file_name());
    if let Some(home) = home {
        let m2 = home.join(".m2").join("repository").join(&relative);
        if m2.is_file() {
            return Some(LocalCachedArtifact {
                path: m2,
                source: ArtifactSource::LocalM2Cache,
                repository: "local-artifact-cache".to_string(),
            });
        }

        let gradle_module = home
            .join(".gradle")
            .join("caches")
            .join("modules-2")
            .join("files-2.1")
            .join(&coordinate.group)
            .join(&coordinate.artifact)
            .join(&coordinate.version);
        if let Ok(hash_dirs) = fs::read_dir(gradle_module) {
            for hash_dir in hash_dirs.flatten() {
                let candidate = hash_dir.path().join(coordinate.file_name());
                if candidate.is_file() {
                    return Some(LocalCachedArtifact {
                        path: candidate,
                        source: ArtifactSource::LocalGradleModuleCache,
                        repository: "local-artifact-cache".to_string(),
                    });
                }
            }
        }
    }

    None
}

#[path = "resolve_pom_metadata.rs"]
mod resolve_pom_metadata;
use resolve_pom_metadata::bounded_regular_read;

#[cfg(test)]
mod producer_native_tests {
    use super::*;
    use crate::jar_build::source_build_receipt;
    use crate::jar_build::source_build_receipt::RECEIPT_KEY;
    use crate::jar_build::source_build_receipt::test_fixtures::resolver_fixture;
    use std::env;

    #[test]
    fn source_build_remote_spelling_reuses_the_managed_repository() -> eyre::Result<()> {
        let (root, _path, entry) = resolver_fixture();
        let resolved = resolver(root.path(), entry, false, false)?;
        let commit = "f33ff1f438caa55d58ef1f0a08091997353afcb8";
        let locked_root = Path::new("$sfm-cache/source-builds/fixture");
        let plain = resolved.source_build_checkout_paths(
            "https://github.com/mekanism/Mekanism",
            commit,
            locked_root,
            &SourceBuildSystem::GradleWrapper,
        )?;
        let trailing_slash = resolved.source_build_checkout_paths(
            "https://github.com/mekanism/Mekanism/",
            commit,
            locked_root,
            &SourceBuildSystem::GradleWrapper,
        )?;
        assert_eq!(plain, trailing_slash);
        Ok(())
    }

    fn resolver(
        root: &Path,
        entry: ArtifactLockEntry,
        refresh: bool,
        materialization_only: bool,
    ) -> eyre::Result<Resolver> {
        let lock = ArtifactLockfile {
            neoform: None,
            schema_version: toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
            minecraft_version: "26.1.2".into(),
            maven_cache_dir: "$sfm-cache/maven".into(),
            allow_local_artifact_cache: false,
            repositories: Vec::new(),
            dependencies: Vec::new(),
            artifacts: vec![entry],
        };
        Resolver::new(
            root.join("maven"),
            Vec::new(),
            refresh,
            false,
            Vec::new(),
            (!materialization_only).then(|| lock.clone()),
            materialization_only.then_some(lock),
            CancellationToken::new(),
        )
    }

    #[test]
    fn producer_native_uses_isolated_locked_output_without_overwriting_old_maven_bytes()
    -> eyre::Result<()> {
        let (root, path, entry) = resolver_fixture();
        let coordinate = MavenCoordinate::parse(entry.coordinate.as_deref().unwrap())?;
        let resolved = resolver(root.path(), entry, false, false)?;
        let old = resolved.cache_path_for(&coordinate);
        fs::create_dir_all(old.parent().unwrap())?;
        fs::write(&old, b"historical Maven bytes")?;
        let artifact = resolved.resolve_artifact(
            ArtifactId::from("receipt"),
            &coordinate,
            ArtifactPurpose::from("native receipt test"),
        )?;
        assert_eq!(artifact.cache_path, path);
        assert_eq!(fs::read(old)?, b"historical Maven bytes");
        assert!(read_artifact_provenance(&path)?.is_some());
        Ok(())
    }

    #[test]
    fn missing_producer_output_checks_recipe_then_refuses_before_effects() -> eyre::Result<()> {
        for absent_parent in [false, true] {
            let (root, path, entry) = resolver_fixture();
            fs::remove_file(&path)?;
            if absent_parent {
                fs::remove_dir(path.parent().expect("fixture output parent"))?;
            }
            let coordinate = MavenCoordinate::parse(entry.coordinate.as_deref().unwrap())?;
            let resolved = resolver(root.path(), entry, false, false)?;
            assert_eq!(
                resolved.producer_cache_path(&coordinate)?,
                Some(path.clone())
            );
            let error = resolved
                .resolve_artifact(
                    ArtifactId::from("missing-producer"),
                    &coordinate,
                    ArtifactPurpose::from("missing producer refusal"),
                )
                .unwrap_err()
                .to_string();
            assert!(
                error.contains("external input closure is not sealed"),
                "{error}"
            );
            assert!(!path.exists());
            assert!(!root.path().join("maven").exists());
            assert!(!root.path().join("source-builds-gix").exists());
        }
        Ok(())
    }

    #[test]
    fn producer_native_missing_or_invalid_proof_refuses_before_cache_sidecar_and_network()
    -> eyre::Result<()> {
        for case in 0..8 {
            let (root, path, mut entry) = resolver_fixture();
            let pin = entry.source_build.as_ref().unwrap().environment[RECEIPT_KEY].clone();
            let receipt = root.path().join(format!("producer-receipts/{pin}.json"));
            match case {
                0 => {
                    entry
                        .source_build
                        .as_mut()
                        .unwrap()
                        .environment
                        .remove(RECEIPT_KEY);
                }
                1 => fs::remove_file(&receipt)?,
                2 => fs::write(&receipt, b"{}")?,
                3 => entry.source_git.as_mut().unwrap().commit = "c".repeat(40),
                4 => {
                    entry.source_git.as_mut().unwrap().remote_url =
                        Some("https://example.invalid/other".into());
                }
                5 => fs::write(&path, b"tampered output")?,
                6 => {
                    entry.source_build.as_mut().unwrap().build_system =
                        SourceBuildSystem::CargoCommand;
                }
                _ => entry.cache_path = "$sfm-cache/../outside.jar".into(),
            }
            let coordinate = MavenCoordinate::parse(entry.coordinate.as_deref().unwrap())?;
            let resolved = resolver(root.path(), entry, false, case == 4)?;
            assert!(
                resolved
                    .resolve_artifact(
                        ArtifactId::from("refusal"),
                        &coordinate,
                        ArtifactPurpose::from("refusal")
                    )
                    .is_err(),
                "case {case}"
            );
            assert!(
                !root.path().join("maven").exists(),
                "refusal created Maven cache case {case}"
            );
            assert!(
                read_artifact_provenance(&path)?.is_none(),
                "refusal wrote provenance case {case}"
            );
            assert!(
                !root.path().join("source-builds-gix").exists(),
                "refusal created checkout case {case}"
            );
        }
        Ok(())
    }

    #[test]
    fn producer_native_direct_cache_plan_and_refresh_cannot_bypass_proof() -> eyre::Result<()> {
        let (root, path, mut entry) = resolver_fixture();
        let coordinate = MavenCoordinate::parse(entry.coordinate.as_deref().unwrap())?;
        let hash = entry.hash;
        entry
            .source_build
            .as_mut()
            .unwrap()
            .environment
            .remove(RECEIPT_KEY);
        let resolved = resolver(root.path(), entry, false, false)?;
        drop(
            resolved
                .cached_artifact_plan(
                    &ArtifactId::from("direct"),
                    &coordinate,
                    path.clone(),
                    &ArtifactPurpose::from("direct"),
                    hash,
                )
                .unwrap_err(),
        );
        assert!(read_artifact_provenance(&path)?.is_none());
        let (root, path, entry) = resolver_fixture();
        let resolved = resolver(root.path(), entry, true, false)?;
        drop(
            resolved
                .resolve_artifact(
                    ArtifactId::from("refresh"),
                    &coordinate,
                    ArtifactPurpose::from("refresh"),
                )
                .unwrap_err(),
        );
        assert!(read_artifact_provenance(&path)?.is_none());
        Ok(())
    }

    #[test]
    #[ignore = "requires the retained local fresh producer outputs; run explicitly with SFM_PRODUCER_REAL_FIXTURE"]
    fn producer_native_real_completed_main_and_api_receipts() -> eyre::Result<()> {
        let root = PathBuf::from(env::var("SFM_PRODUCER_REAL_FIXTURE")?);
        let raw = fs::read_to_string(root.join("canonical-lock.json"))?;
        let current = toolchain_lockfile_schema::read_current(&raw)?;
        let lock = super::super::project_current_lockfile_for_audit(current, "26.1.2");
        let resolved = Resolver::new(
            root.join("minecraft-toolchain/maven"),
            Vec::new(),
            false,
            false,
            Vec::new(),
            Some(lock),
            None,
            CancellationToken::new(),
        )?;
        for notation in [
            "mekanism:Mekanism:26.1.2-10.8.0.86",
            "mekanism:Mekanism:26.1.2-10.8.0.86:api",
        ] {
            let coordinate = MavenCoordinate::parse(notation)?;
            let plan = resolved.resolve_artifact(
                ArtifactId::from("real-producer"),
                &coordinate,
                ArtifactPurpose::from("real completed producer"),
            )?;
            assert!(
                plan.cache_path
                    .to_string_lossy()
                    .contains("producer-outputs")
            );
            assert!(
                source_build_receipt::verify(
                    root.join("minecraft-toolchain").as_path(),
                    &plan.cache_path,
                    Some(notation),
                    plan.content_hash.unwrap(),
                    plan.provenance.source_git.as_ref(),
                    plan.provenance.source_build.as_ref()
                )?
                .is_some()
            );
        }
        Ok(())
    }
}
