use crate::branch_targets;
use crate::branch_targets::BranchQuery;
use crate::branch_targets::WorktreeTarget;
use crate::branch_targets::select_single_worktree_target;
use crate::jar_build;
use crate::paths;
use crate::paths::AppHome;
use crate::paths::CacheHome;
use crate::source_cache::local_cache_path;
use crate::source_projection;
use crate::source_provider::SourceProviderView;
use crate::toolchain_lockfile_schema;
use crate::toolchain_lockfile_schema::parse_document;
#[cfg(test)]
use crate::toolchain_lockfile_schema::read_current;
use crate::toolchain_lockfile_schema::version::v3::ArtifactLockfileV3;
use crate::toolchain_lockfile_schema::version::v3::ArtifactV3;
use crate::toolchain_lockfile_schema::version::v3::ComponentAcquisitionV3;
use crate::toolchain_lockfile_schema::version::v3::DependencyComponentV3;
use crate::toolchain_lockfile_schema::version::v3::DependencyKindV3;
use crate::toolchain_lockfile_schema::version::v3::DependencyRoleV3;
use crate::toolchain_lockfile_schema::version::v3::DependencyScopeV3;
use crate::toolchain_lockfile_schema::version::v3::DependencyV3;
use eyre::Context;
use std::fs::read_to_string;
use std::path::Path;
use std::path::PathBuf;

pub struct DependencyInventory {
    pub target: WorktreeTarget,
    pub lockfile_path: PathBuf,
    pub cache_home: CacheHome,
    pub original_input: String,
    pub lockfile: ArtifactLockfileV3,
}

impl DependencyInventory {
    /// # Errors
    /// Returns an error if the branch query, chosen worktree, or its lockfile cannot be resolved.
    pub fn load(
        query: &BranchQuery,
        cache_home: CacheHome,
        app_home: &AppHome,
    ) -> eyre::Result<Self> {
        let target = select_single_worktree_target(query, app_home)?;
        Self::load_target(target, cache_home)
    }

    /// # Errors
    /// Returns an error if the selected worktree's lockfile cannot be read or validated.
    pub fn load_target(target: WorktreeTarget, cache_home: CacheHome) -> eyre::Result<Self> {
        let lockfile_path = target
            .worktree_path
            .join("platform")
            .join("minecraft")
            .join("sfm-toolchain.lock.json");
        let input = read_to_string(&lockfile_path)
            .wrap_err_with(|| format!("Failed to read {}", lockfile_path.display()))?;
        let lockfile = read_editable(&input)
            .wrap_err_with(|| format!("Failed to load {}", lockfile_path.display()))?;
        Ok(Self {
            target,
            lockfile_path,
            cache_home,
            original_input: input,
            lockfile,
        })
    }

    /// Select the lock emitted for an exact catalogued projection. Historical
    /// worktree source commands continue to use `load_target` above.
    /// # Errors
    /// Returns an error if the selected projection or its lockfile cannot be resolved.
    pub fn load_project(project_root: &Path, cache_home: CacheHome) -> eyre::Result<Self> {
        let (catalog, key) =
            source_projection::core_catalog::CoreCatalog::for_project(project_root)?;
        let projection = catalog.context(&key)?;
        let lockfile_path = catalog
            .repo_root
            .join(catalog.catalog.project_dir(&key)?)
            .join("sfm-toolchain.lock.json");
        let input = read_to_string(&lockfile_path)
            .wrap_err_with(|| format!("Failed to read {}", lockfile_path.display()))?;
        let lockfile = read_editable(&input)
            .wrap_err_with(|| format!("Failed to load {}", lockfile_path.display()))?;
        let target = WorktreeTarget {
            branch: branch_targets::BranchName::new(format!("project:{key}")),
            worktree_path: branch_targets::WorktreePath::new(catalog.repo_root),
            core: false,
            mc_version: Some(branch_targets::MinecraftVersion::parse(
                &projection.minecraft_version,
            )?),
        };
        Ok(Self {
            target,
            lockfile_path,
            cache_home,
            original_input: input,
            lockfile,
        })
    }

    pub fn dependencies(&self) -> impl Iterator<Item = &DependencyV3> {
        self.lockfile.dependencies.iter()
    }

    /// Persist edits without replacing schema-4 feature/profile authority with a runtime projection.
    /// # Errors
    /// Returns an error if the dependency inventory cannot be serialized.
    pub fn to_canonical_json(&self) -> eyre::Result<String> {
        let effective = &self.lockfile;
        let mut document = parse_document(&self.original_input)?.into_v4();
        document.platform = effective.platform.clone();
        document.policy = effective.policy.clone();
        document.repositories.clone_from(&effective.repositories);
        document.dependencies.clone_from(&effective.dependencies);
        document.artifacts.clone_from(&effective.artifacts);
        document.to_canonical_json()
    }

    /// # Errors
    /// Returns an error if the requested dependency is missing from the inventory.
    pub fn dependency(&self, id: &str) -> eyre::Result<&DependencyV3> {
        self.lockfile
            .dependencies
            .iter()
            .find(|dependency| dependency.id == id)
            .ok_or_else(|| eyre::eyre!("Unknown dependency '{id}'."))
    }

    /// # Errors
    /// Returns an error if the requested artifact is missing from the inventory.
    pub fn artifact(&self, component: &DependencyComponentV3) -> eyre::Result<&ArtifactV3> {
        self.artifact_by_id(&component.derived_checks.artifact_id)
            .ok_or_else(|| {
                eyre::eyre!(
                    "Component `{}` references missing artifact `{}`",
                    component.id,
                    component.derived_checks.artifact_id
                )
            })
    }

    #[must_use]
    pub fn artifact_by_id(&self, id: &str) -> Option<&ArtifactV3> {
        self.lockfile
            .artifacts
            .iter()
            .find(|artifact| artifact.id == id)
    }

    /// # Errors
    /// Returns an error if the locked path cannot be resolved against an admitted root.
    pub fn local_path(&self, portable: &Path) -> eyre::Result<PathBuf> {
        if let Some(relative) = paths::portable_cache_relative(portable)? {
            return local_cache_path(&self.cache_home.join("minecraft-toolchain"), &relative);
        }
        if portable.is_absolute() {
            return Ok(portable.to_path_buf());
        }
        Ok(if self.target.branch.0.starts_with("project:") {
            self.lockfile_path
                .parent()
                .ok_or_else(|| eyre::eyre!("Loaded project lockfile has no parent directory"))?
                .join(portable)
        } else {
            self.target
                .worktree_path
                .join("platform")
                .join("minecraft")
                .join(portable)
        })
    }

    /// # Errors
    /// Returns an error if the locked binary artifact cannot be checked.
    pub fn binary_status(
        &self,
        component: &DependencyComponentV3,
    ) -> eyre::Result<AcquisitionStatus> {
        self.locked_file_status(
            &component.derived_checks.cache_path,
            component.derived_checks.expected_hash,
        )
    }

    /// # Errors
    /// Returns an error if the pinned file cannot be inspected or hashed.
    pub fn locked_file_status(
        &self,
        portable: &Path,
        expected: jar_build::hash::ContentHash,
    ) -> eyre::Result<AcquisitionStatus> {
        Ok(AcquisitionStatus::from_locked_file(
            &self.local_path(portable)?,
            expected,
        ))
    }

    /// # Errors
    /// Returns an error if the source provider's locked outputs cannot be inspected.
    pub fn source_status(&self, component: &DependencyComponentV3) -> eyre::Result<SourceStatus> {
        if component.source_providers.is_empty() {
            return Ok(SourceStatus::NoneDeclared);
        }
        let statuses: Vec<_> = component
            .source_providers
            .iter()
            .enumerate()
            .map(|(priority, provider)| SourceProviderView::new(self, provider, priority).status())
            .collect::<eyre::Result<_>>()?;
        Ok(SourceStatus::from_provider_statuses(&statuses))
    }

    pub fn source_providers<'a>(
        &'a self,
        component: &'a DependencyComponentV3,
    ) -> impl Iterator<Item = SourceProviderView<'a>> {
        component
            .source_providers
            .iter()
            .enumerate()
            .map(|(priority, provider)| SourceProviderView::new(self, provider, priority))
    }
}

fn read_editable(input: &str) -> eyre::Result<ArtifactLockfileV3> {
    let document = parse_document(input)?.into_v4();
    Ok(ArtifactLockfileV3 {
        neoform: document.neoform,
        schema_version: toolchain_lockfile_schema::version::v3::SCHEMA_VERSION,
        platform: document.platform,
        policy: document.policy,
        repositories: document.repositories,
        dependencies: document.dependencies,
        artifacts: document.artifacts,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AcquisitionStatus {
    Acquired,
    Missing,
    Stale,
}

impl AcquisitionStatus {
    fn from_locked_file(path: &Path, expected: jar_build::hash::ContentHash) -> Self {
        if !path.is_file() {
            return Self::Missing;
        }
        match jar_build::hash::ContentHash::from_path(path, expected.algorithm) {
            Ok(actual) if actual == expected => Self::Acquired,
            Ok(_) | Err(_) => Self::Stale,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Acquired => "acquired",
            Self::Missing => "missing",
            Self::Stale => "stale",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceStatus {
    NoneDeclared,
    Acquired,
    Partial,
    Missing,
    Stale,
}

impl SourceStatus {
    #[must_use]
    pub(crate) fn from_provider_statuses(statuses: &[Self]) -> Self {
        if statuses.is_empty() {
            Self::NoneDeclared
        } else if statuses.contains(&Self::Stale) {
            Self::Stale
        } else if statuses.iter().all(|status| *status == Self::Acquired) {
            Self::Acquired
        } else if statuses.iter().all(|status| *status == Self::Missing) {
            Self::Missing
        } else {
            Self::Partial
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NoneDeclared => "none-declared",
            Self::Acquired => "acquired",
            Self::Partial => "partial",
            Self::Missing => "missing",
            Self::Stale => "stale",
        }
    }
}

#[must_use]
pub const fn kind_label(kind: DependencyKindV3) -> &'static str {
    match kind {
        DependencyKindV3::Minecraft => "minecraft",
        DependencyKindV3::Loader => "loader",
        DependencyKindV3::Mod => "mod",
        DependencyKindV3::Library => "library",
        DependencyKindV3::Tool => "tool",
    }
}

#[must_use]
pub const fn role_label(role: DependencyRoleV3) -> &'static str {
    match role {
        DependencyRoleV3::Platform => "platform",
        DependencyRoleV3::Integration => "integration",
        DependencyRoleV3::Build => "build",
        DependencyRoleV3::Test => "test",
        DependencyRoleV3::Library => "library",
    }
}

#[must_use]
pub const fn scope_label(scope: DependencyScopeV3) -> &'static str {
    match scope {
        DependencyScopeV3::AnnotationProcessor => "annotation-processor",
        DependencyScopeV3::Codegen => "codegen",
        DependencyScopeV3::Compile => "compile",
        DependencyScopeV3::Runtime => "runtime",
        DependencyScopeV3::GametestCompile => "gametest-compile",
        DependencyScopeV3::GametestRuntime => "gametest-runtime",
        DependencyScopeV3::TestCompile => "test-compile",
        DependencyScopeV3::TestAnnotationProcessor => "test-annotation-processor",
        DependencyScopeV3::TestRuntime => "test-runtime",
        DependencyScopeV3::Bundle => "bundle",
    }
}

#[must_use]
pub fn resolved_version(component: &DependencyComponentV3) -> String {
    match &component.declaration.acquisition {
        ComponentAcquisitionV3::CurseForge(acquisition) => {
            format!("file:{}", acquisition.file_id)
        }
        ComponentAcquisitionV3::Toolchain(acquisition) => acquisition.requested_version.clone(),
        ComponentAcquisitionV3::Maven(_) => component
            .derived_checks
            .resolved_coordinate
            .as_deref()
            .and_then(coordinate_version)
            .unwrap_or("unknown")
            .to_owned(),
        ComponentAcquisitionV3::Http(_) => "http".to_owned(),
        ComponentAcquisitionV3::SourceBuild(acquisition) => {
            format!("source-build:{}", acquisition.artifact_id)
        }
    }
}

fn coordinate_version(coordinate: &str) -> Option<&str> {
    let mut parts = coordinate.split(':');
    parts.next()?;
    parts.next()?;
    parts.next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::branch_targets::BranchName;
    use crate::branch_targets::WorktreePath;
    use crate::jar_build::hash::ContentHash;
    use crate::jar_build::hash::ContentHashAlgorithm;
    use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
    use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
    use std::fs;

    #[test]
    fn editing_preserves_schema_four_profiles_inactive_components_and_jdk_pins() {
        let input = include_str!("../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json");
        let mut original = parse_document(input).unwrap().into_v4();
        original
            .profiles
            .iter_mut()
            .find(|p| p.id == "rust-toolchain")
            .unwrap()
            .features
            .clear();
        original.jdk_pins = Some(vec![JdkPinV4 {
            major: 17,
            vendor: "JetBrains".to_owned(),
            version: "17.0.14".to_owned(),
            build: "b1367.22".to_owned(),
            flavor: "jbrsdk".to_owned(),
            artifacts: vec![JdkArtifactV4 {
                platform: "windows-x64".to_owned(),
                url: "https://cache-redirector.jetbrains.com/intellij-jbr/jbrsdk-17.0.14-windows-x64-b1367.22.zip".to_owned(),
                sha512: "a".repeat(128),
            }],
        }]);
        let input = original.to_canonical_json().unwrap();
        let original = parse_document(&input).unwrap().into_v4();
        let mut inventory = fixture(CacheHome(PathBuf::from("unused-cache")));
        inventory.lockfile = read_editable(&input).unwrap();
        inventory.original_input = input;
        assert_eq!(inventory.lockfile.dependencies, original.dependencies);
        let vox = inventory
            .lockfile
            .dependencies
            .iter_mut()
            .find(|d| d.id == "vox-java")
            .unwrap();
        vox.notes = Some("edited without activating feature".to_owned());
        let output = inventory.to_canonical_json().unwrap();
        let updated = parse_document(&output).unwrap().into_v4();
        assert_eq!(updated.features, original.features);
        assert_eq!(updated.profiles, original.profiles);
        assert_eq!(updated.jdk_pins, original.jdk_pins);
        assert_eq!(updated.artifacts, original.artifacts);
        assert_eq!(updated.dependencies.len(), original.dependencies.len());
        assert_eq!(
            updated
                .dependencies
                .iter()
                .find(|d| d.id == "vox-java")
                .unwrap()
                .notes
                .as_deref(),
            Some("edited without activating feature")
        );
    }

    #[test]
    fn injected_cache_reports_missing_stale_and_acquired_bytes() {
        let directory = tempfile::tempdir().expect("temporary cache");
        let mut inventory = fixture(CacheHome(directory.path().to_path_buf()));
        let dependency_index = inventory
            .lockfile
            .dependencies
            .iter()
            .position(|dependency| dependency.id == "cc-tweaked")
            .expect("CC:Tweaked fixture");
        let expected = ContentHash::from_bytes(b"expected", ContentHashAlgorithm::Blake3);
        inventory.lockfile.dependencies[dependency_index].components[0]
            .derived_checks
            .expected_hash = expected;
        let component = &inventory.lockfile.dependencies[dependency_index].components[0];
        let local = inventory
            .local_path(&component.derived_checks.cache_path)
            .expect("checked fixture inventory");

        assert_eq!(
            inventory
                .binary_status(component)
                .expect("checked fixture inventory"),
            AcquisitionStatus::Missing
        );
        fs::create_dir_all(local.parent().expect("cache parent")).expect("cache parent");
        fs::write(&local, b"wrong").expect("stale fixture");
        assert_eq!(
            inventory
                .binary_status(component)
                .expect("checked fixture inventory"),
            AcquisitionStatus::Stale
        );
        fs::write(&local, b"expected").expect("acquired fixture");
        assert_eq!(
            inventory
                .binary_status(component)
                .expect("checked fixture inventory"),
            AcquisitionStatus::Acquired
        );
    }

    #[test]
    fn windows_spelled_cache_path_resolves_and_checks_bytes_on_every_host() {
        let directory = tempfile::tempdir().expect("temporary cache");
        let mut inventory = fixture(CacheHome(directory.path().to_path_buf()));
        let index = inventory
            .lockfile
            .dependencies
            .iter()
            .position(|dependency| dependency.id == "cc-tweaked")
            .expect("CC:Tweaked fixture");
        let component = &mut inventory.lockfile.dependencies[index].components[0];
        component.derived_checks.cache_path = PathBuf::from(r"$sfm-cache\maven/example\locked.jar");
        component.derived_checks.expected_hash =
            ContentHash::from_bytes(b"expected", ContentHashAlgorithm::Blake3);
        let path = directory
            .path()
            .join("minecraft-toolchain/maven/example/locked.jar");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"expected").unwrap();
        let component = &inventory.lockfile.dependencies[index].components[0];
        assert_eq!(
            inventory
                .local_path(&component.derived_checks.cache_path)
                .expect("checked fixture inventory"),
            path
        );
        assert_eq!(
            inventory
                .binary_status(component)
                .expect("checked fixture inventory"),
            AcquisitionStatus::Acquired
        );
        fs::write(&path, b"wrong").unwrap();
        assert_eq!(
            inventory
                .binary_status(component)
                .expect("checked fixture inventory"),
            AcquisitionStatus::Stale
        );
    }

    #[test]
    fn catalog_source_path_cannot_escape_the_portable_cache_root() {
        use crate::toolchain_lockfile_schema::version::v3::SourceProviderV3;

        let mut inventory = fixture(CacheHome(PathBuf::from("unused-cache")));
        let source = inventory
            .lockfile
            .dependencies
            .iter_mut()
            .flat_map(|dependency| &mut dependency.components)
            .flat_map(|component| &mut component.source_providers)
            .find_map(|provider| match provider {
                SourceProviderV3::PlatformPipeline(provider)
                    if provider.derived_checks.catalog_projection.is_some() =>
                {
                    Some(provider)
                }
                _ => None,
            })
            .expect("catalog source fixture");
        source.derived_checks.tree_cache_path = PathBuf::from(r"$sfm-cache\sources\..\outside");
        assert!(inventory.lockfile.validate().is_err());
    }

    #[test]
    fn malformed_inventory_references_return_errors() {
        let mut inventory = fixture(CacheHome(PathBuf::from("unused-cache")));
        let mut component = inventory
            .dependency("cc-tweaked")
            .expect("fixture dependency")
            .components[0]
            .clone();
        component.derived_checks.artifact_id = "missing-artifact".to_owned();
        drop(inventory.artifact(&component).unwrap_err());
        drop(
            inventory
                .local_path(Path::new(r"$sfm-cache\sources\..\outside"))
                .unwrap_err(),
        );
        component.derived_checks.cache_path = PathBuf::from(r"$sfm-cache\sources\..\outside");
        drop(inventory.binary_status(&component).unwrap_err());
        inventory.target.branch = BranchName::from("project:fixture");
        inventory.lockfile_path = PathBuf::new();
        drop(inventory.local_path(Path::new("relative.jar")).unwrap_err());
    }

    fn fixture(cache_home: CacheHome) -> DependencyInventory {
        let input = include_str!("../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json");
        DependencyInventory {
            target: WorktreeTarget {
                branch: BranchName::from("1.19.2"),
                worktree_path: WorktreePath::from(PathBuf::from("fixture")),
                core: true,
                mc_version: None,
            },
            lockfile_path: PathBuf::from("fixture/sfm-toolchain.lock.json"),
            cache_home,
            original_input: input.to_owned(),
            lockfile: read_current(input).expect("v3 fixture"),
        }
    }

    #[test]
    fn emitted_platform_source_providers_survive_whitespace_and_dependency_edits()
    -> eyre::Result<()> {
        use crate::source_projection::core_catalog::CoreCatalog;
        use crate::source_projection::core_inputs::CORE_ROOT;
        use crate::source_projection::manifestation::render_output;
        use crate::source_projection::projection_definitions::CATALOG_PATH;
        use crate::toolchain_lockfile_schema::version::v3::SourceProviderV3;
        use std::fs;

        const KEY: &str = "sfm-dev/mc-1.21.1";
        const LOCK: &str = "sfm-toolchain.lock.json";
        let fixture = tempfile::tempdir()?;
        let repo = fixture.path();
        let checkout = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(4)
            .unwrap();
        let core = repo.join(CORE_ROOT);
        fs::create_dir_all(&core)?;
        fs::copy(checkout.join(CATALOG_PATH), repo.join(CATALOG_PATH))?;
        fs::copy(checkout.join(CORE_ROOT).join(LOCK), core.join(LOCK))?;
        let catalog = CoreCatalog::load(repo, repo)?;
        let project = repo.join(catalog.catalog.project_dir(KEY)?);
        fs::create_dir_all(&project)?;
        let mut bytes = render_output(&catalog, KEY, LOCK)?.output_bytes;
        bytes.extend_from_slice(b" \n\t\n");
        fs::write(project.join(LOCK), bytes)?;

        let cache = CacheHome(repo.join("unused-cache"));
        let mut inventory = DependencyInventory::load_project(&project, cache.clone())?;
        let platform_providers = |inventory: &DependencyInventory| {
            inventory
                .lockfile
                .dependencies
                .iter()
                .flat_map(|dependency| &dependency.components)
                .flat_map(|component| &component.source_providers)
                .filter_map(|provider| match provider {
                    SourceProviderV3::PlatformPipeline(pipeline) => Some(pipeline.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let expected = platform_providers(&inventory);
        assert_eq!(
            expected.len(),
            2,
            "both Minecraft and NeoForge declare platform pipeline source providers"
        );
        let edited_id = inventory.lockfile.dependencies[0].id.clone();
        inventory.lockfile.dependencies[0].notes = Some("an unrelated dependency note".into());
        fs::write(&inventory.lockfile_path, inventory.to_canonical_json()?)?;
        let reloaded = DependencyInventory::load_project(&project, cache)?;
        assert_eq!(platform_providers(&reloaded), expected);
        assert_eq!(
            reloaded.dependency(&edited_id)?.notes.as_deref(),
            Some("an unrelated dependency note")
        );
        Ok(())
    }
}
