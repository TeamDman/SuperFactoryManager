use super::maven_cache_path::maven_cache_path_for;
use crate::cancellation::CancellationToken;
use crate::jar_build::JavaTrustConfig;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::dev_stat_hash_cache::DevStatHashCache;
use crate::jar_build::engine::ArtifactLockfile;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::Repository;
use crate::jar_build::engine::native_cache_root::NativeCacheRoot;
use eyre::Context as _;
use reqwest::blocking::Client;
use std::path::PathBuf;
use std::sync::Arc;

mod artifact_plan;
mod artifact_resolution;
mod dependency_resolution;
mod local_artifact_resolution;
mod locked_artifact_verification;
mod pom_metadata;
mod producer_artifact_resolution;
mod remote_artifact_resolution;
mod source_build_resolution;

#[derive(Clone, Debug)]
pub(in crate::jar_build::engine) struct Resolver {
    pub(in crate::jar_build::engine) client: Client,
    host: MinecraftToolchainEnvironment,
    java_trust: JavaTrustConfig,
    cache_owner: Option<Arc<NativeCacheRoot>>,
    dev_stat_cache: Option<Arc<DevStatHashCache>>,
    cache_dir: PathBuf,
    repositories: Arc<[Repository]>,
    refresh: bool,
    allow_local_artifact_cache: bool,
    artifact_sources: Arc<[PathBuf]>,
    lockfile: Option<Arc<ArtifactLockfile>>,
    materialization_lockfile: Option<Arc<ArtifactLockfile>>,
    immutable_catalog: bool,
    pub(in crate::jar_build::engine) cancellation_token: CancellationToken,
}

impl Resolver {
    #[expect(
        clippy::too_many_arguments,
        reason = "Resolver construction mirrors the normalized planner state it owns."
    )]
    #[tracing::instrument(
        target = "sfm_build::jar_build::engine::resolve",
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
    pub(in crate::jar_build::engine) fn new(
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
            dev_stat_cache: None,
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

    pub(in crate::jar_build::engine) fn with_cache_owner(
        mut self,
        owner: Option<Arc<NativeCacheRoot>>,
    ) -> Self {
        self.cache_owner = owner;
        self
    }

    pub(in crate::jar_build::engine) fn with_dev_stat_cache(
        mut self,
        cache: Option<Arc<DevStatHashCache>>,
    ) -> Self {
        self.dev_stat_cache = cache;
        self
    }

    pub(in crate::jar_build::engine) fn with_build_environment(
        mut self,
        host: &MinecraftToolchainEnvironment,
        trust: &JavaTrustConfig,
    ) -> Self {
        self.host = host.clone();
        self.java_trust = trust.clone();
        self
    }

    pub(in crate::jar_build::engine) fn require_immutable_catalog(mut self) -> eyre::Result<Self> {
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

    pub(in crate::jar_build::engine) fn candidate_repositories(
        &self,
        coordinate: &MavenCoordinate,
    ) -> Vec<&Repository> {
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

    pub(in crate::jar_build::engine) fn cache_path_for(
        &self,
        coordinate: &MavenCoordinate,
    ) -> PathBuf {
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
}
