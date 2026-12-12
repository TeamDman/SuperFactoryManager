use super::artifact_plan::ArtifactPlan;
use super::artifact_portability_audit::ArtifactPortabilityAudit;
use super::dependency_plan::DependencyPlan;
use super::forge_userdev_plan::ForgeUserdevPlan;
use super::graph_node::GraphNode;
use super::java_plan::JavaPlan;
use super::loader_toolchain_plan::LoaderToolchainPlan;
use super::mcp_config_plan::McpConfigPlan;
use super::minecraft_plan::MinecraftPlan;
use crate::branch_targets::BranchName;
use crate::branch_targets::MinecraftVersion;
use crate::cancellation::CancellationToken;
use crate::jar_build::JavaTrustConfig;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::dev_stat_hash_cache::DevStatHashCache;
use crate::jar_build::engine::compile::BuildProjectIdentity;
use crate::jar_build::engine::compile::JsonOptionalBranchName;
use crate::jar_build::engine::compile::NamedPinnedSdk;
#[cfg(test)]
use crate::jar_build::engine::compile::acquire_named_frozen_download;
#[cfg(test)]
use crate::jar_build::engine::compile::named_sdk_identity;
#[cfg(test)]
use crate::jar_build::engine::compile::read_named_authenticated_file;
#[cfg(test)]
use crate::jar_build::engine::compile::select_project_compile_grammars;
use crate::jar_build::engine::compile::verify_named_sdk_identity;
use crate::jar_build::engine::engine_plan::ParsedDependency;
use crate::jar_build::engine::engine_plan::read_projected_dependencies;
use crate::jar_build::engine::native_cache_root;
use crate::jar_build::engine::resolve::Resolver;
#[cfg(test)]
use crate::jar_build::json_branch_name::JsonBranchName;
use crate::jar_build::json_minecraft_version::JsonMinecraftVersion;
use crate::jar_build::json_path::JsonOptionalPath;
use crate::jar_build::json_path::JsonPath;
use crate::source_projection;
use facet::Facet;
#[cfg(test)]
use reqwest::blocking::Client;
#[cfg(test)]
use sfm_core::hash::ContentHash;
#[cfg(test)]
use sfm_core::hash::ContentHashAlgorithm;
use sfm_lockfile::ArtifactLockfile;
use sfm_lockfile::Repository;
use std::collections::BTreeMap;
#[cfg(test)]
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

#[derive(Debug, Facet)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent build policy flags are serialized as fields in the build plan schema."
)]
pub(crate) struct BuildPlan {
    pub(crate) schema_version: u32,
    pub(crate) mode: String,
    #[facet(proxy = JsonOptionalBranchName, skip_unless_truthy)]
    pub(crate) branch_name: Option<BranchName>,
    #[facet(proxy = JsonMinecraftVersion)]
    pub(crate) minecraft_version: MinecraftVersion,
    #[facet(proxy = JsonOptionalPath, skip_unless_truthy)]
    pub(crate) worktree_path: Option<PathBuf>,
    #[facet(proxy = JsonPath)]
    pub(crate) minecraft_dir: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) gradle_output_jar: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) rust_output_jar: PathBuf,
    #[facet(default, skip_unless_truthy)]
    pub(crate) output_name: Option<String>,
    #[facet(default, skip_unless_truthy)]
    pub(crate) reuse_named_candidate: bool,
    #[facet(proxy = JsonPath)]
    pub(crate) cache_dir: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) common_cache_dir: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) state_dir: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) maven_cache_dir: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) minecraft_cache_dir: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) minecraft_version_cache_dir: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) minecraft_assets_dir: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) minecraft_libraries_dir: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) lockfile_path: PathBuf,
    #[facet(skip_serializing)]
    pub(crate) lockfile: Option<ArtifactLockfile>,
    pub(crate) java: JavaPlan,
    pub(crate) java_release: u32,
    pub(crate) refresh: bool,
    #[facet(default, skip_unless_truthy)]
    pub(crate) rebuild_shared_mcp: bool,
    pub(crate) allow_local_artifact_cache: bool,
    #[facet(skip_serializing)]
    pub(crate) artifact_sources: Vec<PathBuf>,
    pub(crate) properties: BTreeMap<String, String>,
    pub(crate) repositories: Vec<Repository>,
    pub(crate) loader_toolchain: LoaderToolchainPlan,
    pub(crate) artifacts: Vec<ArtifactPlan>,
    pub(crate) minecraft: MinecraftPlan,
    pub(crate) forge_userdev: Option<ForgeUserdevPlan>,
    pub(crate) mcp_config: Option<McpConfigPlan>,
    pub(crate) dependencies: Vec<DependencyPlan>,
    pub(crate) graph: Vec<GraphNode>,
    pub(crate) artifact_portability: ArtifactPortabilityAudit,
    pub(crate) warnings: Vec<String>,
    #[facet(skip_unless_truthy)]
    pub(crate) catalog_project:
        Option<source_projection::native_project_target::NativeProjectReceipt>,
    #[facet(skip_serializing, opaque)]
    pub(crate) identity: BuildProjectIdentity,
    #[facet(default, proxy = JsonOptionalPath, skip_serializing_if = Option::is_none)]
    pub(crate) derived_cache_root: Option<PathBuf>,
    #[facet(skip_serializing, opaque)]
    pub(crate) cache_owner: Option<Arc<native_cache_root::NativeCacheRoot>>,
    #[facet(skip_serializing, opaque)]
    pub(crate) pinned_sdk: Option<Arc<NamedPinnedSdk>>,
    #[facet(skip_serializing, opaque)]
    pub(crate) sdk_rechecked_once: Arc<AtomicBool>,
    #[facet(skip_serializing, opaque)]
    pub(crate) host: MinecraftToolchainEnvironment,
    #[facet(skip_serializing, opaque)]
    pub(crate) java_trust: JavaTrustConfig,
}

impl BuildPlan {
    pub(crate) fn catalog_project(
        &self,
    ) -> Option<&source_projection::catalog_owned_project::CatalogOwnedProject> {
        self.identity.catalog_project()
    }

    pub(crate) fn catalog_owner(
        &self,
    ) -> Option<(
        &source_projection::catalog_owned_project::CatalogOwnedProject,
        &source_projection::native_project_target::NativeProjectTarget,
    )> {
        self.identity.catalog_owner()
    }

    pub(crate) fn is_catalog_release(&self) -> bool {
        self.identity.is_catalog_release()
    }

    pub(crate) fn repository_root(&self) -> &Path {
        self.identity.repository_root()
    }

    pub(crate) fn target_label(&self) -> String {
        match &self.identity {
            BuildProjectIdentity::Worktree { branch, .. } => branch.as_str().to_owned(),
            BuildProjectIdentity::Catalog { target, .. } => target.receipt.projection_key.clone(),
        }
    }

    pub(crate) fn recheck_named_inputs(&self) -> eyre::Result<()> {
        self.identity.recheck()
    }

    pub(crate) fn before_named_acquisition(&self) -> eyre::Result<()> {
        self.recheck_named_inputs()
    }

    pub(crate) fn recheck_named_sdk(&self) -> eyre::Result<()> {
        if !self.identity.is_catalog_owned() {
            return Ok(());
        }
        if !self.is_catalog_release()
            && !self.refresh
            && self.pinned_sdk.is_some()
            && self.sdk_rechecked_once.load(Ordering::Acquire)
        {
            return Ok(());
        }
        self.recheck_named_sdk_strict()?;
        self.sdk_rechecked_once.store(true, Ordering::Release);
        Ok(())
    }

    pub(crate) fn recheck_named_sdk_strict(&self) -> eyre::Result<()> {
        if self.identity.is_catalog_owned() {
            if let Some(selected) = &self.pinned_sdk {
                selected.recheck_lock(
                    &self.lockfile_path,
                    selected.pin.major,
                    &CancellationToken::new(),
                )?;
            }
            if let Some(selected) = &self.pinned_sdk {
                eyre::ensure!(
                    self.java.pin_spec_identity.as_deref()
                        == Some(selected.spec_identity().as_str()),
                    "Planned JBRSDK spec differs from its held exact pin"
                );
            }
            verify_named_sdk_identity(&self.java)?;
        }
        Ok(())
    }

    pub(crate) fn dev_stat_hash_cache(&self) -> Option<Arc<DevStatHashCache>> {
        if self.refresh || self.is_catalog_release() {
            None
        } else {
            Some(DevStatHashCache::for_common_cache_dir(
                &self.common_cache_dir,
            ))
        }
    }

    pub(crate) fn resolver(&self, cancellation: &CancellationToken) -> eyre::Result<Resolver> {
        let resolver = Resolver::new(
            self.maven_cache_dir.clone(),
            self.repositories.clone(),
            self.refresh,
            self.allow_local_artifact_cache,
            self.artifact_sources.clone(),
            self.lockfile.clone(),
            self.lockfile.clone(),
            cancellation.clone(),
        )?
        .with_cache_owner(self.cache_owner.clone())
        .with_build_environment(&self.host, &self.java_trust)
        .with_dev_stat_cache(self.dev_stat_hash_cache());
        if self.identity.is_catalog_owned() {
            resolver.require_immutable_catalog()
        } else {
            Ok(resolver)
        }
    }

    pub(crate) fn parsed_dependencies(&self) -> eyre::Result<Vec<ParsedDependency>> {
        read_projected_dependencies(&self.lockfile_path)
    }
}

#[cfg(test)]
mod named_compile_wire_tests {
    use super::*;
    use std::io;

    #[test]
    fn legacy_worktree_java_directory_is_not_rewritten() {
        let root = PathBuf::from("legacy-worktree");
        let identity = BuildProjectIdentity::Worktree {
            branch: BranchName::from("1.19.2"),
            root: root.clone(),
        };
        assert_eq!(identity.minecraft_dir(), root.join("platform/minecraft"));
    }

    #[derive(Facet)]
    struct LegacyIdentityWire {
        schema_version: u32,
        #[facet(proxy = JsonBranchName)]
        branch_name: BranchName,
        #[facet(proxy = JsonPath)]
        worktree_path: PathBuf,
        #[facet(proxy = JsonPath)]
        minecraft_dir: PathBuf,
    }

    #[derive(Facet)]
    struct AdditiveIdentityWire {
        schema_version: u32,
        #[facet(proxy = JsonOptionalBranchName, skip_unless_truthy)]
        branch_name: Option<BranchName>,
        #[facet(proxy = JsonOptionalPath, skip_unless_truthy)]
        worktree_path: Option<PathBuf>,
        #[facet(proxy = JsonPath)]
        minecraft_dir: PathBuf,
        #[facet(skip_unless_truthy)]
        catalog_project: Option<String>,
    }

    #[test]
    fn named_compile_wire_preserves_legacy_identity_bytes_and_order() -> eyre::Result<()> {
        let legacy = LegacyIdentityWire {
            schema_version: 1,
            branch_name: BranchName::from("1.19.2"),
            worktree_path: PathBuf::from("example/repository"),
            minecraft_dir: PathBuf::from("example/repository/platform/minecraft"),
        };
        let additive = AdditiveIdentityWire {
            schema_version: legacy.schema_version,
            branch_name: Some(legacy.branch_name.clone()),
            worktree_path: Some(legacy.worktree_path.clone()),
            minecraft_dir: legacy.minecraft_dir.clone(),
            catalog_project: None,
        };
        assert_eq!(
            facet_json::to_string(&legacy)?,
            facet_json::to_string(&additive)?
        );
        Ok(())
    }

    #[test]
    fn named_compile_wire_has_no_fabricated_branch_or_worktree() -> eyre::Result<()> {
        let wire = AdditiveIdentityWire {
            schema_version: 2,
            branch_name: None,
            worktree_path: None,
            minecraft_dir: PathBuf::from("projections/arbitrary/nested/project"),
            catalog_project: Some("exact-owned-receipt".to_owned()),
        };
        let json = facet_json::to_string(&wire)?;
        assert!(!json.contains("branch_name"));
        assert!(!json.contains("worktree_path"));
        assert!(json.contains("catalog_project"));
        Ok(())
    }

    #[test]
    fn named_compile_authenticated_file_reads_are_bounded() -> eyre::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("version.json");
        fs::write(&path, b"bounded bytes")?;
        assert_eq!(read_named_authenticated_file(&path, 13)?, b"bounded bytes");
        drop(read_named_authenticated_file(&path, 12).unwrap_err());
        drop(read_named_authenticated_file(&path, u64::MAX).unwrap_err());
        Ok(())
    }

    #[test]
    fn named_compile_grammar_selection_requires_baseline_and_complete_optional_pair()
    -> eyre::Result<()> {
        let baseline = [
            "src/main/antlr/sfml/SFML.g4",
            "src/main/antlr/toml/TomlLexer.g4",
            "src/main/antlr/toml/TomlParser.g4",
        ];
        assert_eq!(select_project_compile_grammars(baseline)?, baseline);
        let mut complete = baseline.to_vec();
        complete.extend([
            "src/main/antlr/antlr4/ANTLRv4Lexer.g4",
            "src/main/antlr/antlr4/ANTLRv4Parser.g4",
        ]);
        assert_eq!(
            select_project_compile_grammars(complete.iter().copied())?,
            complete
        );
        drop(select_project_compile_grammars(baseline.iter().take(2).copied()).unwrap_err());
        complete.pop();
        drop(select_project_compile_grammars(complete).unwrap_err());
        let mut unexpected = baseline.to_vec();
        unexpected.push("src/main/antlr/new/Unreviewed.g4");
        drop(select_project_compile_grammars(unexpected).unwrap_err());
        Ok(())
    }

    #[test]
    fn named_compile_corrupt_existing_parent_and_child_refuse_without_repair() -> eyre::Result<()> {
        let directory = tempfile::tempdir()?;
        let client = Client::builder().build()?;
        let token = CancellationToken::new();
        for algorithm in [ContentHashAlgorithm::Blake3, ContentHashAlgorithm::Sha1] {
            let path = directory.path().join(format!("input-{algorithm}.bin"));
            let bad_sibling = path.with_extension("bin.bad.kept");
            let bytes = b"corrupted";
            fs::write(&path, bytes)?;
            fs::write(&bad_sibling, b"prior recovery")?;
            let expected = ContentHash::from_bytes(b"expected!", algorithm);
            drop(
                acquire_named_frozen_download(
                    None,
                    &token,
                    &client,
                    "https://never-contact.invalid/input",
                    &path,
                    &expected,
                    64,
                    Some(9),
                    || {
                        eyre::bail!("fixture forbids missing-file acquisition effects");
                    },
                )
                .unwrap_err(),
            );
            assert_eq!(fs::read(&path)?, bytes);
            assert_eq!(fs::read(&bad_sibling)?, b"prior recovery");
            let files = fs::read_dir(directory.path())?
                .map(|entry| entry.map(|item| item.path()))
                .collect::<io::Result<Vec<_>>>()?;
            assert!(
                files
                    .iter()
                    .filter(|file| file
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().contains(".bad")))
                    .all(|file| file
                        .extension()
                        .is_some_and(|extension| extension == "kept"))
            );
        }
        Ok(())
    }

    #[test]
    fn named_compile_valid_existing_bytes_are_used_without_contacting_url() -> eyre::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("valid.bin");
        let bytes = b"verified existing bytes";
        fs::write(&path, bytes)?;
        let hash = ContentHash::from_bytes(bytes, ContentHashAlgorithm::Sha1);
        let actual = acquire_named_frozen_download(
            None,
            &CancellationToken::new(),
            &Client::builder().build()?,
            "https://never-contact.invalid/input",
            &path,
            &hash,
            64,
            Some(u64::try_from(bytes.len())?),
            || {
                eyre::bail!("fixture forbids missing-file acquisition effects");
            },
        )?;
        assert_eq!(actual, bytes);
        assert_eq!(fs::read(&path)?, bytes);
        Ok(())
    }

    #[test]
    fn named_compile_sdk_rechecks_refuse_each_changed_execution_input_without_rekey()
    -> eyre::Result<()> {
        let directory = tempfile::tempdir()?;
        let home = directory.path();
        fs::create_dir_all(home.join("bin"))?;
        fs::create_dir_all(home.join("lib"))?;
        let java_path = home
            .join("bin")
            .join(if cfg!(windows) { "java.exe" } else { "java" });
        let javac_path = home
            .join("bin")
            .join(if cfg!(windows) { "javac.exe" } else { "javac" });
        let paths = [
            java_path.clone(),
            javac_path,
            home.join("release"),
            home.join("lib/modules"),
        ];
        for path in &paths {
            fs::write(path, b"original")?;
        }
        let mut java = JavaPlan {
            executable: java_path,
            home: Some(home.to_path_buf()),
            version_output: "fixture Java 17".to_owned(),
            major_version: 17,
            selection: "explicit".to_owned(),
            pin_url: None,
            pin_sha512: None,
            pin_spec_identity: None,
            execution_identity: None,
            java_trust_sha256: None,
        };
        let identity = named_sdk_identity(&java)?;
        java.execution_identity = Some(identity.clone());
        verify_named_sdk_identity(&java)?;
        for path in &paths {
            fs::write(path, b"changed")?;
            assert!(verify_named_sdk_identity(&java).is_err());
            assert_eq!(java.execution_identity.as_deref(), Some(identity.as_str()));
            fs::write(path, b"original")?;
            verify_named_sdk_identity(&java)?;
        }
        Ok(())
    }
}
