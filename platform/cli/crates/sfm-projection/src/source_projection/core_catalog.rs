//! Read the one authoritative catalog and its core-owned feature registry.
//!
//! No legacy manifest, imported snapshot, Git object or generated source root
//! participates in loading a named projection's explicit template context.

use super::context::ProjectionContext;
use super::oracle_compare::ComparisonPolicy;
#[cfg(any(test, feature = "test-fixtures"))]
use super::projection_definition::ProjectionDefinition;
use super::projection_definition::SUPPORTED_TARGETS;
use super::projection_definitions::CATALOG_PATH;
use super::projection_definitions::ProjectionDefinitions;
#[cfg(any(test, feature = "test-fixtures"))]
use super::projection_environment::ProjectionEnvironment;
use super::projections_document::ProjectionCatalogV1;
use super::provenance::sha256;
use super::sfm_projection_feature_registry::SfmProjectionFeatureRegistry;
pub use super::sfm_repo_path::MAX_CATALOG_INPUT_BYTES;
use super::sfm_repo_path::SfmRepoPath;
pub use super::sfm_repo_path::read_bounded_input;
#[cfg(any(test, feature = "test-fixtures"))]
use crate::mod_version::ModVersion;
use eyre::Result;
use eyre::ensure;
use sfm_core::paths::AppHome;
use std::collections::BTreeMap;
#[cfg(any(test, feature = "test-fixtures"))]
use std::fs;
use std::num::NonZeroUsize;
use std::ops::Range;
use std::path::Path;
#[cfg(any(test, feature = "test-fixtures"))]
use std::path::PathBuf;
use std::str::from_utf8;
use std::sync::OnceLock;
use std::thread;

#[derive(Debug)]
pub struct CoreCatalog {
    pub repo_root: SfmRepoPath,
    pub catalog: ProjectionDefinitions,
    pub feature_registry: SfmProjectionFeatureRegistry,
    catalog_bytes: Box<[u8]>,
    pub comparison_policy: ComparisonPolicy,
    feature_section: Range<usize>,
    catalog_sha256: OnceLock<String>,
    feature_definitions_sha256: OnceLock<String>,
    read_pool: OnceLock<Result<rayon::ThreadPool, String>>,
}

pub(super) const MAX_RECHECK_READ_THREADS: usize = 16;

pub(super) fn new_recheck_read_pool() -> Result<rayon::ThreadPool> {
    let threads = thread::available_parallelism()
        .map_or(4, NonZeroUsize::get)
        .min(MAX_RECHECK_READ_THREADS);
    Ok(rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .thread_name(|index| format!("sfm-recheck-read-{index}"))
        .build()?)
}

impl CoreCatalog {
    pub(super) fn recheck_read_pool(&self) -> Result<&rayon::ThreadPool> {
        self.read_pool
            .get_or_init(|| new_recheck_read_pool().map_err(|error| error.to_string()))
            .as_ref()
            .map_err(|error| eyre::eyre!("cannot start bounded catalog read workers: {error}"))
    }

    /// Load an explicit checkout or discover the Git worktree containing the invocation.
    ///
    /// # Errors
    /// Returns an error if discovery fails or the checkout's catalog is invalid.
    pub fn load_for_invocation(repo_root: Option<&Path>, invocation_dir: &Path) -> Result<Self> {
        Self::load_path(SfmRepoPath::discover(repo_root, invocation_dir)?)
    }

    /// Load an explicit checkout, discover the containing SFM Git worktree, or
    /// fall back to the configured default repo root in [`AppHome`].
    ///
    /// # Errors
    /// Returns an error if discovery fails or the checkout's catalog is invalid.
    pub fn load_for_invocation_with_app_home(
        repo_root: Option<&Path>,
        invocation_dir: &Path,
        app_home: &AppHome,
    ) -> Result<Self> {
        Self::load_path(SfmRepoPath::discover_for_app_home(
            repo_root,
            invocation_dir,
            app_home,
        )?)
    }

    /// Resolve an existing projection through its containing checkout's catalog.
    /// No generated-history file or version inferred from a directory name is used.
    ///
    /// # Errors
    /// Rejects an unsafe root, missing/invalid catalog, or a directory that is not
    /// exactly a catalogued projection root.
    pub fn for_project(project_root: &Path) -> Result<(Self, String)> {
        let (repo_root, project_root) = SfmRepoPath::containing_projections_file(project_root)?;
        let loaded = Self::load_path(repo_root)?;
        let key = loaded
            .catalog
            .key_for_project(&loaded.repo_root, &project_root)?
            .to_owned();
        Ok((loaded, key))
    }

    /// Load explicit projection selectors and validate every catalog entry.
    ///
    /// # Errors
    /// Rejects unsafe/reparse roots, oversized or malformed metadata, invalid
    /// keys/features, unsupported contexts and missing feature prerequisites.
    pub fn load(repo_root: &Path, invocation_dir: &Path) -> Result<Self> {
        Self::load_path(SfmRepoPath::resolve(repo_root, invocation_dir)?)
    }

    /// Read and validate the authored projection metadata at the checked root.
    ///
    /// # Errors
    /// Rejects invalid, oversized, or inaccessible metadata.
    #[tracing::instrument(level = "info", skip_all, name = "projection_catalog_load")]
    pub fn load_path(repo_root: SfmRepoPath) -> Result<Self> {
        let catalog_bytes = repo_root.read_metadata(CATALOG_PATH, MAX_CATALOG_INPUT_BYTES)?;
        Self::from_captured_metadata(repo_root, catalog_bytes)
    }

    ///
    /// # Errors
    /// Fails when captured catalog or feature bytes cannot be parsed or validated.
    pub fn from_captured_metadata(repo_root: SfmRepoPath, catalog_bytes: Vec<u8>) -> Result<Self> {
        ensure!(
            catalog_bytes.len() as u64 <= MAX_CATALOG_INPUT_BYTES,
            "catalog metadata exceeds the {MAX_CATALOG_INPUT_BYTES}-byte limit"
        );
        let (document, feature_section) = ProjectionCatalogV1::parse(from_utf8(&catalog_bytes)?)?;
        Ok(Self {
            repo_root,
            catalog: document.projections,
            feature_registry: document.features,
            comparison_policy: document.comparison_policy,
            feature_section,
            catalog_bytes: catalog_bytes.into_boxed_slice(),
            catalog_sha256: OnceLock::new(),
            feature_definitions_sha256: OnceLock::new(),
            read_pool: OnceLock::new(),
        })
    }

    #[must_use]
    pub fn catalog_bytes(&self) -> &[u8] {
        &self.catalog_bytes
    }

    #[cfg(any(test, feature = "test-fixtures"))]
    ///
    /// # Errors
    /// Fails if the catalog document cannot be serialized.
    pub fn to_document_json(&self) -> Result<String> {
        let document = ProjectionCatalogV1 {
            schema_version: 1,
            features: self.feature_registry.clone(),
            projections: self.catalog.clone(),
            comparison_policy: self.comparison_policy.clone(),
        };
        let mut json = facet_json::to_string_pretty(&document)?;
        json.push('\n');
        Ok(json)
    }

    /// SHA-256 provenance for the exact catalog bytes parsed at load time.
    #[must_use]
    pub fn catalog_sha256(&self) -> &str {
        self.catalog_sha256
            .get_or_init(|| sha256(self.catalog_bytes()))
    }

    /// Identity of the feature declarations, independent of other catalog metadata.
    #[must_use]
    pub fn feature_definitions_sha256(&self) -> &str {
        self.feature_definitions_sha256
            .get_or_init(|| sha256(&self.catalog_bytes[self.feature_section.clone()]))
    }

    /// Resolve the exact typed template context of one safe catalog key.
    ///
    /// # Errors
    /// Rejects an unknown key or an invalid/unsupported entry. Directory names
    /// are never used to infer Minecraft version or feature defaults.
    pub fn context(&self, key: &str) -> Result<ProjectionContext> {
        let entry = self.catalog.entry(key)?;
        let target = entry.target_id()?;
        let mut targets = SUPPORTED_TARGETS
            .iter()
            .map(|(id, _)| (format!("mc_{}", id.replace('.', "_")), *id == target))
            .collect::<BTreeMap<_, _>>();
        let forge_loader = matches!(target, "1.19.2" | "1.19.4" | "1.20");
        targets.insert("forge".to_owned(), forge_loader);
        targets.insert("neoforge".to_owned(), !forge_loader);
        Ok(ProjectionContext {
            mod_version: Some(entry.mod_version.to_string()),
            minecraft_version: entry.minecraft_version.clone(),
            preset: key.to_owned(),
            environment: entry.environment.as_str().to_owned(),
            projection_key: key.to_owned(),
            features: entry.feature_flags(&self.feature_registry)?,
            targets,
        })
    }
}

/// Read one bounded checked metadata or single-file preview input.
///
/// # Errors
/// Rejects escaping/reparse paths, non-files, failed I/O and inputs over 1 MiB,
/// including growth observed after the initial metadata inspection.
pub fn read_bounded_catalog_input(root: &Path, relative: &str) -> Result<Vec<u8>> {
    read_bounded_input(root, relative, MAX_CATALOG_INPUT_BYTES)
}

#[cfg(any(test, feature = "test-fixtures"))]
#[must_use]
pub fn fixture_catalog_json(projections: &str, features: &str) -> String {
    format!(r#"{{"schema_version":1,"features":{features},"projections":{projections}}}"#)
}

/// Minimal catalog fixture for consumers of generated projects; no source or
/// generation-history snapshots are involved.
#[cfg(any(test, feature = "test-fixtures"))]
///
/// # Errors
/// Fails if the fixture catalog or its generated directory cannot be written.
pub fn write_project_catalog_fixture(repo: &Path, key: &str, version: &str) -> Result<PathBuf> {
    let catalog_path = repo.join(CATALOG_PATH);
    let parent = catalog_path
        .parent()
        .ok_or_else(|| eyre::eyre!("catalog fixture path has no parent"))?;
    fs::create_dir_all(parent)?;
    let catalog = ProjectionDefinitions(BTreeMap::from([(
        key.to_owned(),
        ProjectionDefinition {
            mod_version: ModVersion::parse("4.34.0")?,
            minecraft_version: version.to_owned(),
            environment: ProjectionEnvironment::Release,
            features: vec![],
            oracle: None,
        },
    )]));
    fs::write(
        repo.join(CATALOG_PATH),
        fixture_catalog_json(
            &catalog.to_json(&SfmProjectionFeatureRegistry::test_registry([]))?,
            "{}",
        ),
    )?;
    let root = repo.join(catalog.project_dir(key)?);
    fs::create_dir_all(&root)?;
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_lookup_uses_catalog_values_without_generation_history() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join(CATALOG_PATH).parent().unwrap()).unwrap();
        fs::write(temp.path().join(CATALOG_PATH), fixture_catalog_json(r#"{"custom/mc-1.19.2":{"minecraft_version":"1.21","mod_version":"4.34.0","environment":"dev","features":[]}}"#, r#"{"echo":{"supported_targets":["1.21.0"],"requires":[]}}"#)).unwrap();
        let project = temp
            .path()
            .join("platform/minecraft/projections/custom/mc-1.19.2");
        fs::create_dir_all(project.join("src")).unwrap();
        let catalog_path = temp.path().join(CATALOG_PATH);
        let original_catalog = fs::read(&catalog_path).unwrap();
        let (loaded, key) = CoreCatalog::for_project(&project).unwrap();
        assert!(loaded.catalog_sha256.get().is_none());
        assert!(loaded.feature_definitions_sha256.get().is_none());
        assert_eq!(key, "custom/mc-1.19.2");
        assert_eq!(loaded.context(&key).unwrap().minecraft_version, "1.21");
        drop(CoreCatalog::for_project(&project.join("src")).unwrap_err());
        fs::remove_file(catalog_path).unwrap();
        assert_eq!(loaded.catalog_sha256(), sha256(&original_catalog));
        assert!(loaded.feature_definitions_sha256.get().is_none());
        drop(CoreCatalog::for_project(&project).unwrap_err());
    }

    #[test]
    fn catalog_values_not_nested_key_spelling_choose_runtime_and_flags() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join(CATALOG_PATH).parent().unwrap()).unwrap();
        fs::write(temp.path().join(CATALOG_PATH), fixture_catalog_json(r#"{"custom/mc-1.19.2":{"minecraft_version":"1.21","mod_version":"4.34.0","environment":"dev","features":[]}}"#, r#"{"echo":{"supported_targets":["1.21.0"],"requires":[]}}"#))
        .unwrap();
        let loaded = CoreCatalog::load(Path::new("."), temp.path()).unwrap();
        let context = loaded.context("custom/mc-1.19.2").unwrap();
        assert_eq!(context.minecraft_version, "1.21");
        assert_eq!(context.environment, "dev");
        assert!(!context.features["echo"]);
        assert!(context.targets["mc_1_21_0"]);
        assert!(context.targets["neoforge"]);
        assert!(!context.targets["forge"]);
        drop(loaded.context("unknown").unwrap_err());
    }
}
