// Included in the engine namespace after engine_model.rs.

#[path = "native_cache_root.rs"]
mod native_cache_root;

#[must_use]
pub fn resolve_native_cache_path(
    repository: &Path,
    explicit: Option<&Path>,
    cache_home: Option<&CacheHome>,
) -> PathBuf {
    if let Some(explicit) = explicit {
        return explicit.to_path_buf();
    }
    if let Some(cache_home) = cache_home {
        let simplified = dunce::simplified(&cache_home.0);
        return if simplified.exists() {
            dunce::canonicalize(simplified).unwrap_or_else(|_| simplified.to_path_buf())
        } else {
            simplified.to_path_buf()
        };
    }
    dunce::simplified(repository).join("sfm-toolchain-data")
}

pub(crate) fn catalog_native_cache_path(repository: &Path, explicit: Option<&Path>) -> PathBuf {
    resolve_native_cache_path(repository, explicit, None)
}

pub struct SelectedSourceCache {
    home: CacheHome,
    _owner: Arc<native_cache_root::NativeCacheRoot>,
}

impl SelectedSourceCache {
    #[must_use]
    pub fn home(&self) -> &CacheHome {
        &self.home
    }
}

pub(crate) fn select_source_cache_with_home(
    repository: &Path,
    explicit: Option<&Path>,
    cache_home: Option<&CacheHome>,
    cancellation: &CancellationToken,
) -> eyre::Result<SelectedSourceCache> {
    // Branch selectors obtain their worktree path from Git, which may use '/' on
    // Windows. The native cache guard requires the actual canonical spelling.
    let repository = dunce::canonicalize(repository)?;
    let path = resolve_native_cache_path(&repository, explicit, cache_home);
    let owner = native_cache_root::NativeCacheRoot::acquire_for_source(
        &path,
        &repository,
        &repository.join("platform/minecraft"),
        cancellation,
    )?;
    Ok(SelectedSourceCache {
        home: CacheHome(owner.path().to_path_buf()),
        _owner: owner,
    })
}

/// # Errors
/// Returns an error if the repository or native source cache cannot be opened.
pub fn select_source_cache(
    repository: &Path,
    explicit: Option<&Path>,
    cancellation: &CancellationToken,
) -> eyre::Result<SelectedSourceCache> {
    select_source_cache_with_home(repository, explicit, None, cancellation)
}

/// # Errors
/// Returns an error if the branch does not select one worktree or its source cache cannot be opened.
pub fn select_branch_source_cache_with_home(
    branch: &BranchSelector,
    explicit: Option<&Path>,
    cache_home: Option<&CacheHome>,
    cancellation: &CancellationToken,
    app_home: &AppHome,
) -> eyre::Result<SelectedSourceCache> {
    let target = branch_targets::select_single_worktree_target(
        &branch.clone().into_query(app_home)?,
        app_home,
    )?;
    select_source_cache_with_home(
        target.worktree_path.as_path(),
        explicit,
        cache_home,
        cancellation,
    )
}

/// # Errors
/// Returns an error if the project cannot be resolved in its catalog or the cache cannot be opened.
pub fn select_project_source_cache_with_home(
    project_root: &Path,
    explicit: Option<&Path>,
    cache_home: Option<&CacheHome>,
    cancellation: &CancellationToken,
) -> eyre::Result<SelectedSourceCache> {
    let (catalog, _) = source_projection::core_catalog::CoreCatalog::for_project(project_root)?;
    select_source_cache_with_home(&catalog.repo_root, explicit, cache_home, cancellation)
}

/// # Errors
/// Returns an error if the project cannot be resolved in its catalog or the cache cannot be opened.
pub fn select_project_source_cache(
    project_root: &Path,
    explicit: Option<&Path>,
    cancellation: &CancellationToken,
) -> eyre::Result<SelectedSourceCache> {
    select_project_source_cache_with_home(project_root, explicit, None, cancellation)
}

#[cfg(test)]
mod catalog_native_cache_path_tests {
    use super::*;

    #[test]
    fn catalog_cache_defaults_to_the_selected_checkout_and_preserves_override() {
        let repository = Path::new("D:/selected/repository");
        assert_eq!(
            catalog_native_cache_path(repository, None),
            repository.join("sfm-toolchain-data")
        );
        let override_path = Path::new("D:/selected/shared-cache");
        assert_eq!(
            catalog_native_cache_path(repository, Some(override_path)),
            override_path
        );
    }

    #[cfg(windows)]
    #[test]
    fn catalog_cache_simplifies_verbatim_selected_checkout_without_simplifying_override() {
        let repository = Path::new(r"\\?\D:\selected\repository");
        assert_eq!(
            catalog_native_cache_path(repository, None),
            PathBuf::from(r"D:\selected\repository\sfm-toolchain-data")
        );
        let override_path = Path::new(r"\\?\D:\selected\shared-cache");
        assert_eq!(
            catalog_native_cache_path(repository, Some(override_path)),
            override_path
        );
    }

    #[test]
    fn source_cache_uses_selected_checkout_and_guarded_explicit_override() -> eyre::Result<()> {
        let temporary = tempfile::tempdir()?;
        let repository = temporary.path().join("checkout");
        fs::create_dir_all(repository.join("platform/minecraft"))?;
        let repository = dunce::canonicalize(repository)?;
        let cancel = CancellationToken::new();
        let selected = select_source_cache(&repository, None, &cancel)?;
        assert_eq!(selected.home().0, repository.join("sfm-toolchain-data"));

        let override_path = temporary.path().join("shared");
        let overridden = select_source_cache(&repository, Some(&override_path), &cancel)?;
        assert_eq!(overridden.home().0, override_path);
        assert!(override_path.join(".sfm-native-cache-root.json").is_file());
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn source_cache_accepts_git_style_slashes_for_selected_worktree() -> eyre::Result<()> {
        let temporary = tempfile::tempdir()?;
        let repository = temporary.path().join("checkout");
        fs::create_dir_all(repository.join("platform/minecraft"))?;
        let repository = dunce::canonicalize(repository)?;
        let git_spelling = PathBuf::from(repository.to_string_lossy().replace('\\', "/"));
        let selected = select_source_cache(&git_spelling, None, &CancellationToken::new())?;
        assert_eq!(selected.home().0, repository.join("sfm-toolchain-data"));
        Ok(())
    }

    #[test]
    fn source_cache_rejects_existing_unmarked_or_mismatched_roots() -> eyre::Result<()> {
        let temporary = tempfile::tempdir()?;
        let repository = temporary.path().join("checkout");
        fs::create_dir_all(repository.join("platform/minecraft"))?;
        let repository = dunce::canonicalize(repository)?;
        let unmarked = temporary.path().join("unmarked");
        fs::create_dir(&unmarked)?;
        let cancel = CancellationToken::new();
        assert!(select_source_cache(&repository, Some(&unmarked), &cancel).is_err());
        let mismatched = temporary.path().join("mismatched");
        fs::create_dir(&mismatched)?;
        fs::write(
            mismatched.join(".sfm-native-cache-root.json"),
            b"wrong owner",
        )?;
        assert!(select_source_cache(&repository, Some(&mismatched), &cancel).is_err());
        assert_eq!(
            fs::read(mismatched.join(".sfm-native-cache-root.json"))?,
            b"wrong owner"
        );
        Ok(())
    }
}

/// # Errors
/// Returns an error if the requested cache root cannot be admitted for this project.
pub fn preflight_named_cache_root(
    path: &Path,
    repository: &Path,
    source: &Path,
    sdk: &Path,
) -> eyre::Result<PathBuf> {
    native_cache_root::NativeCacheRoot::preflight(
        path,
        dunce::simplified(repository),
        dunce::simplified(source),
        dunce::simplified(sdk),
    )
}

/// A selected lock-pinned JBR and its held native-root/SDK reader capability.
/// The ordinary cache-root path remains for explicit SDKs and unpinned locks.
#[derive(Debug)]
pub struct NamedPinnedSdk {
    owner: Arc<native_cache_root::NativeCacheRoot>,
    repository: PathBuf,
    source_project: PathBuf,
    pin: toolchain_lockfile_schema::version::v4::JdkPinV4,
    artifact: toolchain_lockfile_schema::version::v4::JdkArtifactV4,
    home: PathBuf,
}

impl NamedPinnedSdk {
    #[must_use]
    pub fn home(&self) -> &Path {
        &self.home
    }

    #[must_use]
    pub fn cache_root(&self) -> &Path {
        self.owner.path()
    }

    fn owner(&self) -> Arc<native_cache_root::NativeCacheRoot> {
        Arc::clone(&self.owner)
    }

    fn spec_identity(&self) -> String {
        let mut evidence = format!("sfm:pinned_jbrsdk_spec@1\nmajor={}\n", self.pin.major);
        for field in [
            self.pin.vendor.as_str(),
            self.pin.version.as_str(),
            self.pin.build.as_str(),
            self.pin.flavor.as_str(),
            self.artifact.platform.as_str(),
            self.artifact.url.as_str(),
            self.artifact.sha512.as_str(),
        ] {
            // Length prefixes keep the identity unambiguous without depending
            // on a host path, local preference, or non-selected platforms.
            let _ = writeln!(evidence, "{}:{field}", field.len());
        }
        source_projection::provenance::sha256(evidence.as_bytes())
    }

    fn recheck(&self, cancellation: &CancellationToken) -> eyre::Result<()> {
        self.owner.recheck_verified_pinned_sdk(cancellation)
    }

    /// # Errors
    /// Returns an error if the selected lockfile changed or cannot be rechecked.
    pub fn recheck_lock(
        &self,
        lockfile: &Path,
        required_major: u32,
        cancellation: &CancellationToken,
    ) -> eyre::Result<()> {
        let input = fs::read_to_string(lockfile)?;
        let pins = toolchain_lockfile_schema::read_jdk_pins(&input)?
            .ok_or_else(|| eyre::eyre!("Selected JBRSDK pin disappeared from projection lock"))?;
        let platform = jdk::host_jbrsdk_platform().unwrap_or("unsupported-host");
        let crate::jdk::JdkSource::Pinned { pin, artifact } =
            jdk::select_jdk_source(None, Some(&pins), required_major, platform)?
        else {
            eyre::bail!("Selected JBRSDK pin disappeared from projection lock");
        };
        eyre::ensure!(
            pin == &self.pin && artifact == &self.artifact,
            "Selected JBRSDK pin changed after native admission"
        );
        self.recheck(cancellation)
    }
}

#[derive(Clone, Copy)]
pub enum SdkAvailability<'a> {
    InstallIfMissing,
    #[cfg_attr(not(windows), allow(dead_code))]
    ExistingOnly(Option<&'a [JdkPinV4]>),
}

fn trace_warm_sdk_stage(phase: &str, started: Instant) {
    tracing::info!(phase, elapsed_ms = started.elapsed().as_millis(), "warm_run_stage");
}

/// # Errors
/// Returns an error if the locked SDK cannot be resolved or its identity does not match.
pub fn select_named_pinned_sdk(
    host: &MinecraftToolchainEnvironment,
    root: &Path,
    repository: &Path,
    source_project: &Path,
    required_major: u32,
    availability: SdkAvailability<'_>,
    cancellation: &CancellationToken,
) -> eyre::Result<Option<Arc<NamedPinnedSdk>>> {
    let parsed_pins;
    let pins = match availability {
        SdkAvailability::InstallIfMissing => {
            let lockfile = source_project.join("sfm-toolchain.lock.json");
            let input = fs::read_to_string(&lockfile).wrap_err_with(|| {
                format!("Cannot select the projection's pinned JBRSDK without {}", lockfile.display())
            })?;
            parsed_pins = toolchain_lockfile_schema::read_jdk_pins(&input)?;
            parsed_pins.as_deref()
        }
        SdkAvailability::ExistingOnly(pins) => pins,
    };
    let Some(pins) = pins else {
        return Ok(None);
    };
    let platform = jdk::host_jbrsdk_platform().unwrap_or("unsupported-host");
    let crate::jdk::JdkSource::Pinned { pin, artifact } =
        jdk::select_jdk_source(None, Some(pins), required_major, platform)?
    else {
        eyre::bail!("Selected lock has no exact pinned JBRSDK");
    };
    #[cfg(windows)]
    let cache = root.join("minecraft-toolchain/jbrsdk");
    #[cfg(windows)]
    let _existing = match availability {
        SdkAvailability::ExistingOnly(_) => Some((
            super::local_dependency_cache::lease_artifact_ancestors(&cache.join("archives"))?,
            super::local_dependency_cache::lease_artifact_ancestors(&cache.join("installs"))?,
        )),
        SdkAvailability::InstallIfMissing => None,
    };
    let root_owner = native_cache_root::NativeCacheRoot::acquire_for_source(
        root, repository, source_project, cancellation,
    )?;
    let image_started = Instant::now();
    let mut image = match availability {
        SdkAvailability::InstallIfMissing => {
            let cache = root_owner.prepare_directory("minecraft-toolchain/jbrsdk", cancellation)?;
            jdk_artifact_cache::acquire_verified_pinned_jbrsdk_zip(pin, artifact, &cache, false)?
        }
        #[cfg(windows)]
        SdkAvailability::ExistingOnly(_) => jdk_artifact_cache::open_existing_pinned_jbrsdk(pin, artifact, &cache)?,
        #[cfg(not(windows))]
        SdkAvailability::ExistingOnly(_) => eyre::bail!("Checking installed Forge SDKs requires Windows"),
    };
    trace_warm_sdk_stage("warm_sdk_acquire_image", image_started);
    let preflight_started = Instant::now();
    native_cache_root::NativeCacheRoot::preflight_for_verified_pinned_sdk(
        root,
        repository,
        source_project,
        &mut image,
        pin,
        artifact,
    )?;
    trace_warm_sdk_stage("warm_sdk_root_preflight", preflight_started);
    let home = image.home().to_path_buf();
    let owner_started = Instant::now();
    let owner = native_cache_root::NativeCacheRoot::acquire_for_verified_pinned_sdk(
        root,
        repository,
        source_project,
        image,
        pin,
        artifact,
        cancellation,
    )?;
    trace_warm_sdk_stage("warm_sdk_owner_capture", owner_started);
    refuse_named_sdk_jvm_overrides(|name| host.value(name))?;
    let resolved = jdk::resolve_pinned_java_from_verified_home(host, &home, pin, artifact)?;
    eyre::ensure!(
        resolved.home.as_deref() == Some(home.as_path()),
        "Selected pinned JBRSDK home differs from the held native-root SDK"
    );
    let selected = Arc::new(NamedPinnedSdk {
        owner,
        repository: repository.to_path_buf(),
        source_project: source_project.to_path_buf(),
        pin: pin.clone(),
        artifact: artifact.clone(),
        home,
    });
    let final_started = Instant::now();
    if matches!(availability, SdkAvailability::InstallIfMissing) {
        selected.recheck_lock(
            &source_project.join("sfm-toolchain.lock.json"),
            required_major,
            cancellation,
        )?;
    }
    trace_warm_sdk_stage("warm_sdk_selection_recheck", final_started);
    Ok(Some(selected))
}

#[cfg(all(test, windows))]
mod named_pinned_sdk_selection_tests {
    use crate::jar_build::JavaTrustConfig;
    use super::*;
    use crate::jdk::select_jdk_source;
    use crate::toolchain_lockfile_schema;

    #[test]
    fn changed_lock_pin_and_wrong_root_fail_before_reuse() -> eyre::Result<()> {
        let temporary = tempfile::tempdir()?;
        let repository = dunce::canonicalize(temporary.path())?.join("repository");
        let source = repository.join("platform").join("minecraft");
        fs::create_dir_all(&source)?;
        let root = repository.join("sfm-toolchain-data");
        let cancellation = CancellationToken::new();
        let owner = native_cache_root::NativeCacheRoot::acquire_for_source(
            &root,
            &repository,
            &source,
            &cancellation,
        )?;
        let lockfile = source.join("sfm-toolchain.lock.json");
        let input = include_str!("../../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json");
        fs::write(&lockfile, input)?;
        let pins = toolchain_lockfile_schema::read_jdk_pins(input)?
            .ok_or_else(|| eyre::eyre!("SDK fixture has no pins"))?;
        let crate::jdk::JdkSource::Pinned { pin, artifact } =
            select_jdk_source(None, Some(&pins), 17, "windows-x64")?
        else {
            eyre::bail!("SDK fixture has no Windows Java 17 pin");
        };
        let selected = Arc::new(NamedPinnedSdk {
            owner,
            repository: repository.clone(),
            source_project: source,
            pin: pin.clone(),
            artifact: artifact.clone(),
            home: root.join("synthetic-sdk-not-admitted"),
        });
        let identity = BuildProjectIdentity::Worktree {
            branch: BranchName::from("1.19.2"),
            root: repository,
        };
        let wrong_root = NamedCompileOptions {
            cache_home: None,
            host: MinecraftToolchainEnvironment::default(),
            java_trust: JavaTrustConfig::default(),
            java_home: selected.home().to_path_buf(),
            cache_root: Some(root.join("wrong-root")),
            pinned_sdk: Some(Arc::clone(&selected)),
            isolated_project_cache: None,
            rebuild_shared_mcp: false,
            explain_rebuild: false,
            wait_for_build_lock: false,
        };
        assert!(
            selected_named_cache_owner(&wrong_root, &identity, &cancellation)
                .unwrap_err()
                .to_string()
                .contains("differs from its selected owner")
        );
        let mut changed_pin = selected.pin.clone();
        changed_pin.version.push_str("-different");
        let changed = NamedPinnedSdk {
            owner: Arc::clone(&selected.owner),
            repository: selected.repository.clone(),
            source_project: selected.source_project.clone(),
            pin: changed_pin,
            artifact: selected.artifact.clone(),
            home: selected.home.clone(),
        };
        assert!(
            changed
                .recheck_lock(&lockfile, 17, &cancellation)
                .unwrap_err()
                .to_string()
                .contains("pin changed")
        );
        fs::write(&lockfile, b"changed lock bytes")?;
        assert!(selected.recheck_lock(&lockfile, 17, &cancellation).is_err());
        Ok(())
    }
}

#[derive(Clone, Debug)]
enum BuildProjectIdentity {
    Worktree {
        branch: BranchName,
        root: PathBuf,
    },
    Catalog {
        project: Arc<source_projection::catalog_owned_project::CatalogOwnedProject>,
        target: Arc<source_projection::native_project_target::NativeProjectTarget>,
    },
}

impl BuildProjectIdentity {
    fn catalog_project(
        &self,
    ) -> Option<&source_projection::catalog_owned_project::CatalogOwnedProject> {
        match self {
            Self::Worktree { .. } => None,
            Self::Catalog { project, .. } => Some(project),
        }
    }

    fn catalog_target(
        &self,
    ) -> Option<&source_projection::native_project_target::NativeProjectTarget> {
        match self {
            Self::Worktree { .. } => None,
            Self::Catalog { target, .. } => Some(target),
        }
    }

    fn catalog_owner(
        &self,
    ) -> Option<(
        &source_projection::catalog_owned_project::CatalogOwnedProject,
        &source_projection::native_project_target::NativeProjectTarget,
    )> {
        match self {
            Self::Worktree { .. } => None,
            Self::Catalog { project, target } => Some((project, target)),
        }
    }

    fn is_catalog_release(&self) -> bool {
        self.catalog_project().is_some_and(|project| {
            project.receipt().environment
                == source_projection::projection_environment::ProjectionEnvironment::Release
        })
    }

    fn legacy_branch(&self) -> Option<&BranchName> {
        match self {
            Self::Worktree { branch, .. } => Some(branch),
            Self::Catalog { .. } => None,
        }
    }

    fn repository_root(&self) -> &Path {
        match self {
            Self::Worktree { root, .. } => root,
            Self::Catalog { project, .. } => project.repo_root(),
        }
    }

    fn minecraft_dir(&self) -> PathBuf {
        match self {
            Self::Worktree { root, .. } => root.join("platform/minecraft"),
            Self::Catalog { project, .. } => {
                // Ownership keeps its canonical path in the checked handle.
                // Java NIO tools reject Windows verbatim prefixes in arguments;
                // simplify only when dunce proves equivalent Win32 spelling.
                dunce::simplified(project.project_root()).to_path_buf()
            }
        }
    }

    fn recheck(&self) -> eyre::Result<()> {
        if let Self::Catalog { project, target } = self {
            target.recheck_with_project(project)?;
        }
        Ok(())
    }

    fn is_catalog_owned(&self) -> bool {
        matches!(self, Self::Catalog { .. })
    }
}

// Optional wire fields retain the old string representation and ordering when
// Some. Catalog targets never fabricate a BranchName or a worktree-path alias.
#[derive(Clone, Debug, Facet)]
#[facet(transparent)]
struct JsonOptionalBranchName(Option<String>);

impl TryFrom<&Option<BranchName>> for JsonOptionalBranchName {
    type Error = String;
    fn try_from(value: &Option<BranchName>) -> Result<Self, Self::Error> {
        Ok(Self(
            value.as_ref().map(|branch| branch.as_str().to_owned()),
        ))
    }
}

impl TryFrom<JsonOptionalBranchName> for Option<BranchName> {
    type Error = String;
    fn try_from(value: JsonOptionalBranchName) -> Result<Self, Self::Error> {
        Ok(value.0.map(BranchName::from))
    }
}

#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each independent planning flag is copied directly from the caller's build options."
)]
struct NativePlanningOptions {
    host: MinecraftToolchainEnvironment,
    java_trust: super::JavaTrustConfig,
    cache_home: Option<CacheHome>,
    output_name: Option<String>,
    reuse_named_candidate: bool,
    derived_cache_root: Option<Arc<native_cache_root::NativeCacheRoot>>,
    pinned_sdk: Option<Arc<NamedPinnedSdk>>,
    isolated_project_cache: Option<String>,
    mode: BuildMode,
    java_home: Option<PathBuf>,
    refresh: bool,
    allow_local_artifact_cache: bool,
    artifact_sources: Vec<PathBuf>,
    require_portable_artifacts: bool,
}

impl From<&BuildOptions> for NativePlanningOptions {
    fn from(value: &BuildOptions) -> Self {
        Self {
            cache_home: value.cache_home.clone(),
            host: value.host.clone(),
            java_trust: value.java_trust.clone(),
            derived_cache_root: None,
            pinned_sdk: None,
            isolated_project_cache: None,
            output_name: value.output_name.clone(),
            reuse_named_candidate: false,
            mode: value.mode,
            java_home: value.java_home.clone(),
            refresh: value.refresh,
            allow_local_artifact_cache: value.allow_local_artifact_cache,
            artifact_sources: value.artifact_sources.clone(),
            require_portable_artifacts: value.require_portable_artifacts,
        }
    }
}

impl BuildPlan {
    fn catalog_project(
        &self,
    ) -> Option<&source_projection::catalog_owned_project::CatalogOwnedProject> {
        self.identity.catalog_project()
    }

    fn catalog_owner(
        &self,
    ) -> Option<(
        &source_projection::catalog_owned_project::CatalogOwnedProject,
        &source_projection::native_project_target::NativeProjectTarget,
    )> {
        self.identity.catalog_owner()
    }

    fn is_catalog_release(&self) -> bool {
        self.identity.is_catalog_release()
    }

    fn repository_root(&self) -> &Path {
        self.identity.repository_root()
    }

    fn target_label(&self) -> String {
        match &self.identity {
            BuildProjectIdentity::Worktree { branch, .. } => branch.as_str().to_owned(),
            BuildProjectIdentity::Catalog { target, .. } => target.receipt.projection_key.clone(),
        }
    }

    fn recheck_named_inputs(&self) -> eyre::Result<()> {
        self.identity.recheck()
    }

    fn before_named_acquisition(&self) -> eyre::Result<()> {
        self.recheck_named_inputs()
    }

    fn recheck_named_sdk(&self) -> eyre::Result<()> {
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

    fn resolver(&self, cancellation: &CancellationToken) -> eyre::Result<Resolver> {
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
        .with_build_environment(&self.host, &self.java_trust);
        if self.identity.is_catalog_owned() {
            resolver.require_immutable_catalog()
        } else {
            Ok(resolver)
        }
    }

    fn parsed_dependencies(&self) -> eyre::Result<Vec<ParsedDependency>> {
        read_projected_dependencies(&self.lockfile_path)
    }
}

#[derive(Debug)]
pub struct NamedCompileOptions {
    pub host: MinecraftToolchainEnvironment,
    pub java_trust: super::JavaTrustConfig,
    pub cache_home: Option<CacheHome>,
    pub java_home: PathBuf,
    pub cache_root: Option<PathBuf>,
    pub pinned_sdk: Option<Arc<NamedPinnedSdk>>,
    pub isolated_project_cache: Option<String>,
    pub rebuild_shared_mcp: bool,
    pub explain_rebuild: bool,
    pub wait_for_build_lock: bool,
}

fn selected_named_cache_owner(
    options: &NamedCompileOptions,
    identity: &BuildProjectIdentity,
    cancellation: &CancellationToken,
) -> eyre::Result<Option<Arc<native_cache_root::NativeCacheRoot>>> {
    if let Some(selected) = &options.pinned_sdk {
        let root = options.cache_root.as_deref().ok_or_else(|| {
            eyre::eyre!("Pinned native SDK requires its selected guarded cache root")
        })?;
        let source_project = identity.minecraft_dir();
        eyre::ensure!(
            root == selected.cache_root()
                && options.java_home == selected.home()
                && dunce::canonicalize(identity.repository_root())?
                    == dunce::canonicalize(&selected.repository)?
                && dunce::canonicalize(&source_project)?
                    == dunce::canonicalize(&selected.source_project)?,
            "Pinned native SDK root, source or home differs from its selected owner"
        );
        selected.recheck(cancellation)?;
        return Ok(Some(Arc::clone(&selected.owner)));
    }
    options
        .cache_root
        .as_deref()
        .map(|path| {
            native_cache_root::NativeCacheRoot::acquire(
                path,
                identity.repository_root(),
                &identity.minecraft_dir(),
                &options.java_home,
                cancellation,
            )
        })
        .transpose()
}

use crate::jdk::ResolvedJava;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
#[cfg(windows)]
use crate::jar_build::forge_cache_recipe::RecipeJava;

fn resolve_checked_java_home(
    host: &MinecraftToolchainEnvironment,
    home: &Path,
    pins: Option<&[JdkPinV4]>,
    required_major: u32,
    common_cache: &Path,
    cancellation: &CancellationToken,
) -> eyre::Result<ResolvedJava> {
    resolve_named_java_with_verified_spelling(home, cancellation, |launch_home| {
        jdk::resolve_java_for_lockfile(
            host, Some(launch_home), pins, required_major, &common_cache.join("jbrsdk"), true,
        )
    })
}

fn java_plan_from_resolution(
    mut resolved: ResolvedJava, pinned: Option<&NamedPinnedSdk>,
) -> eyre::Result<JavaPlan> {
    if let Some(selected) = pinned {
        eyre::ensure!(
            resolved.home.as_deref() == Some(selected.home())
                && resolved.major_version == selected.pin.major,
            "Planned Java does not match the held exact JBRSDK pin"
        );
        "lockfile-pin".clone_into(&mut resolved.selection);
        resolved.pin_url = Some(selected.artifact.url.clone());
        resolved.pin_sha512 = Some(selected.artifact.sha512.to_ascii_lowercase());
    }
    Ok(JavaPlan {
        executable: resolved.executable,
        home: resolved.home,
        version_output: resolved.version_output,
        major_version: resolved.major_version,
        selection: resolved.selection,
        pin_url: resolved.pin_url,
        pin_sha512: resolved.pin_sha512,
        pin_spec_identity: pinned.map(NamedPinnedSdk::spec_identity),
        execution_identity: None,
        java_trust_sha256: None,
    })
}

#[cfg(windows)]
fn forge_check_recipe_java(
    options: &NamedCompileOptions,
    project: &CatalogOwnedProject,
    lock_pins: Option<&[JdkPinV4]>,
    common_cache: &Path,
    cancellation: &CancellationToken,
) -> eyre::Result<RecipeJava> {
    cancellation.bail_if_cancelled()?;
    refuse_named_sdk_jvm_overrides(|name| options.host.value(name))?;
    let major = u32::from(project.receipt().java_major);
    let java_trust_sha256 = options.java_trust.for_major(major)?.as_deref()
        .map(super::java_trust::JavaTrust::identity);
    let (pin_sha512, execution_identity) = if let Some(pinned) = &options.pinned_sdk {
        eyre::ensure!(
            pinned.home() == options.java_home && pinned.pin.major == major,
            "Selected Forge SDK does not match the projection"
        );
        // The Forge recipe uses the selected archive digest directly.
        (Some(pinned.artifact.sha512.to_ascii_lowercase()), None)
    } else {
        let resolved = resolve_checked_java_home(
            &options.host, &options.java_home, lock_pins, major, common_cache, cancellation,
        )?;
        let java = java_plan_from_resolution(resolved, None)?;
        (None, Some(named_sdk_identity(&java)?))
    };
    Ok(RecipeJava {
        home: options.java_home.to_str().map(str::to_owned),
        pin_sha512,
        execution_identity,
        java_trust_sha256,
    })
}

fn named_sdk_identity(java: &JavaPlan) -> eyre::Result<String> {
    let home = java
        .home
        .as_deref()
        .ok_or_else(|| eyre::eyre!("named compile requires an explicit verified SDK home"))?;
    if java.selection == "lockfile-pin" {
        let spec = java.pin_spec_identity.as_deref().ok_or_else(|| {
            eyre::eyre!("Pinned SDK requires its verified portable spec identity")
        })?;
        let pin_url = java
            .pin_url
            .as_deref()
            .ok_or_else(|| eyre::eyre!("Pinned SDK requires its exact selected archive URL"))?;
        let pin_sha512 = java
            .pin_sha512
            .as_deref()
            .ok_or_else(|| eyre::eyre!("Pinned SDK requires its exact selected archive SHA-512"))?;
        eyre::ensure!(
            spec.starts_with("sha256:") && pin_sha512.len() == 128,
            "Pinned SDK spec or archive identity is malformed"
        );
        let expected_java = home
            .join("bin")
            .join(if cfg!(windows) { "java.exe" } else { "java" });
        eyre::ensure!(
            java.executable == expected_java,
            "Pinned SDK executable is not the selected home Java"
        );
        let mut evidence = format!("sfm:native_sdk_identity@2\nmajor={}\n", java.major_version);
        for field in [spec, pin_url, pin_sha512, java.version_output.as_str()] {
            writeln!(evidence, "{}:{field}", field.len())?;
        }
        for (relative, path) in [
            ("bin/java", expected_java),
            (
                "bin/javac",
                home.join("bin")
                    .join(if cfg!(windows) { "javac.exe" } else { "javac" }),
            ),
            ("release", home.join("release")),
            ("lib/modules", home.join("lib").join("modules")),
        ] {
            require_named_regular_file(&path, &fs::symlink_metadata(&path)?)?;
            let hash = ContentHash::from_path(&path, ContentHashAlgorithm::Blake3)?;
            writeln!(evidence, "{relative}={hash}")?;
        }
        return Ok(source_projection::provenance::sha256(evidence.as_bytes()));
    }
    let javac = home
        .join("bin")
        .join(if cfg!(windows) { "javac.exe" } else { "javac" });
    let mut evidence = format!(
        "sfm:native_sdk_identity@1\n{}\n{}\n",
        java.version_output,
        home.display()
    );
    for path in [
        &java.executable,
        &javac,
        &home.join("release"),
        &home.join("lib/modules"),
    ] {
        require_named_regular_file(path, &fs::symlink_metadata(path)?)?;
        let hash = ContentHash::from_path(path, ContentHashAlgorithm::Blake3)?;
        writeln!(evidence, "{}={hash}", path.display())?;
    }
    Ok(source_projection::provenance::sha256(evidence.as_bytes()))
}

fn verify_named_sdk_identity(java: &JavaPlan) -> eyre::Result<()> {
    let captured = java
        .execution_identity
        .as_deref()
        .ok_or_else(|| eyre::eyre!("named SDK identity was not captured"))?;
    eyre::ensure!(
        named_sdk_identity(java)? == captured,
        "named SDK bytes changed after preparation; refusing cache reuse or subprocess without rekeying"
    );
    Ok(())
}

#[cfg(test)]
mod portable_pinned_sdk_identity_tests {
    use super::*;

    fn fixture(home: &Path, spec: &str) -> eyre::Result<JavaPlan> {
        fs::create_dir_all(home.join("bin"))?;
        fs::create_dir_all(home.join("lib"))?;
        let executable = home
            .join("bin")
            .join(if cfg!(windows) { "java.exe" } else { "java" });
        for path in [
            executable.clone(),
            home.join("bin")
                .join(if cfg!(windows) { "javac.exe" } else { "javac" }),
            home.join("release"),
            home.join("lib").join("modules"),
        ] {
            fs::write(path, b"same verified test bytes")?;
        }
        Ok(JavaPlan {
            executable,
            home: Some(home.to_path_buf()),
            version_output: "openjdk version \"17.0.14\"".to_owned(),
            major_version: 17,
            selection: "lockfile-pin".to_owned(),
            pin_url: Some("https://vendor.example/selected.zip".to_owned()),
            pin_sha512: Some("a".repeat(128)),
            pin_spec_identity: Some(spec.to_owned()),
            execution_identity: None,
            java_trust_sha256: None,
        })
    }

    #[test]
    fn pinned_identity_reuses_across_safe_home_paths_but_not_changed_pin_or_bytes()
    -> eyre::Result<()> {
        let temporary = tempfile::tempdir()?;
        let first = fixture(
            &temporary.path().join("first"),
            &format!("sha256:{}", "b".repeat(64)),
        )?;
        let mut second = fixture(
            &temporary.path().join("second"),
            &format!("sha256:{}", "b".repeat(64)),
        )?;
        let identity = named_sdk_identity(&first)?;
        assert_eq!(identity, named_sdk_identity(&second)?);
        second.execution_identity = Some(identity.clone());
        verify_named_sdk_identity(&second)?;
        second.pin_spec_identity = Some(format!("sha256:{}", "c".repeat(64)));
        assert_ne!(identity, named_sdk_identity(&second)?);
        second.pin_spec_identity = first.pin_spec_identity.clone();
        second.pin_sha512 = Some("d".repeat(128));
        assert_ne!(identity, named_sdk_identity(&second)?);
        second.pin_sha512 = first.pin_sha512.clone();
        fs::write(
            second.home.as_ref().unwrap().join("lib/modules"),
            b"changed bytes",
        )?;
        assert!(verify_named_sdk_identity(&second).is_err());
        Ok(())
    }
}

fn download_compile_child(
    context: &ExecutionContext<'_>,
    client: &Client,
    role: authenticated_minecraft_inputs::MinecraftCompileDownload,
    path: &Path,
) -> eyre::Result<()> {
    use authenticated_minecraft_inputs::MinecraftCompileDownload as Role;

    if let Some(inputs) = &context.plan.minecraft.authenticated_inputs {
        context.plan.recheck_named_inputs()?;
        let request = inputs.download(role)?;
        return acquire_authenticated_child(context, client, inputs, request, path);
    }
    let url = match role {
        Role::ClientJar => &context.plan.minecraft.client_jar_url,
        Role::ServerJar => &context.plan.minecraft.server_jar_url,
        Role::ClientMappings => required_minecraft_mapping_url(
            context,
            context.plan.minecraft.client_mappings_url.as_deref(),
            "client",
        )?,
        Role::ServerMappings => required_minecraft_mapping_url(
            context,
            context.plan.minecraft.server_mappings_url.as_deref(),
            "server",
        )?,
    };
    download_to_path(
        context.plan.cache_owner.as_deref(),
        &context.cancellation_token,
        client,
        url,
        path,
    )
}

fn acquire_authenticated_child(
    context: &ExecutionContext<'_>,
    client: &Client,
    inputs: &authenticated_minecraft_inputs::AuthenticatedMinecraftInputs,
    request: &authenticated_minecraft_inputs::AuthenticatedMinecraftChild,
    path: &Path,
) -> eyre::Result<()> {
    context.plan.recheck_named_inputs()?;
    acquire_authenticated_child_bytes(context, client, inputs, request, path)
}

// Cached library batches bracket this helper with exact-project checks. Every
// cache miss still rechecks the real owner immediately before each effect.
fn acquire_authenticated_child_bytes(
    context: &ExecutionContext<'_>,
    client: &Client,
    inputs: &authenticated_minecraft_inputs::AuthenticatedMinecraftInputs,
    request: &authenticated_minecraft_inputs::AuthenticatedMinecraftChild,
    path: &Path,
) -> eyre::Result<()> {
    let raw = acquire_named_frozen_download(
        context.plan.cache_owner.as_deref(),
        &context.cancellation_token,
        client,
        request.url(),
        path,
        request.expected_hash(),
        request.expected_bytes(),
        Some(request.expected_bytes()),
        || context.plan.before_named_acquisition(),
    )?;
    inputs.verify_child_bytes(request, &raw)?;
    context.assert_allowed_input(path)?;
    Ok(())
}

fn read_named_authenticated_file(path: &Path, maximum: u64) -> eyre::Result<Vec<u8>> {
    let mut raw = Vec::new();
    File::open(path)?
        .take(
            maximum
                .checked_add(1)
                .ok_or_else(|| eyre::eyre!("authenticated byte limit overflow"))?,
        )
        .read_to_end(&mut raw)?;
    eyre::ensure!(
        u64::try_from(raw.len())? <= maximum,
        "authenticated input exceeds its bounded byte limit: {}",
        path.display()
    );
    Ok(raw)
}

/// Exact missing-only acquisition. Existing corrupt bytes refuse under lock
/// without quarantine, repair, replacement or .bad sibling cleanup.
#[expect(
    clippy::too_many_arguments,
    reason = "The missing-effect callback retains the exact owner before acquisition and publication."
)]
fn acquire_named_frozen_download(
    cache_owner: Option<&native_cache_root::NativeCacheRoot>,
    cancellation: &CancellationToken,
    client: &Client,
    url: &str,
    path: &Path,
    expected: &ContentHash,
    maximum: u64,
    exact_size: Option<u64>,
    before_missing_effect: impl Fn() -> eyre::Result<()>,
) -> eyre::Result<Vec<u8>> {
    acquire_named_frozen_download_verified(
        cache_owner,
        cancellation,
        client,
        url,
        path,
        maximum,
        |bytes| verify_named_download_bytes(bytes, expected, exact_size),
        before_missing_effect,
    )
}

// Keep complete SHA-256 supplement pins outside the legacy 20-byte ContentHash
// representation. Both algorithms use this same locked, create-only path.
#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "Keep missing-only acquisition, all verification boundaries and one terminal observation on every returned result together."
)]
#[tracing::instrument(name = "named_input_acquisition", level = "info", skip_all, fields(artifact_path = %path.display()))]
fn acquire_named_frozen_download_verified(
    cache_owner: Option<&native_cache_root::NativeCacheRoot>,
    cancellation: &CancellationToken,
    client: &Client,
    url: &str,
    path: &Path,
    maximum: u64,
    verify: impl Fn(&[u8]) -> eyre::Result<()>,
    before_missing_effect: impl Fn() -> eyre::Result<()>,
) -> eyre::Result<Vec<u8>> {
    let operation_id = tracing::Span::current().id().map(|id| id.into_u64());
    let started = Instant::now();
    let mut acquisition_source = "not_selected";
    let mut observed_bytes = None;
    let mut network_request_attempts = 0_u64;
    let mut published = false;
    let result = (|| -> eyre::Result<Vec<u8>> {
        cancellation.bail_if_cancelled()?;
        let mut existing = || -> eyre::Result<Option<Vec<u8>>> {
            let metadata = match fs::symlink_metadata(path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(error) => return Err(error.into()),
            };
            acquisition_source = "existing";
            require_named_regular_file(path, &metadata)?;
            let bytes = read_named_authenticated_file(path, maximum)?;
            let length = u64::try_from(bytes.len())?;
            observed_bytes = Some(length);
            verify(&bytes)?;
            tracing::info!(
                phase = "named_input.acquire",
                event = "verified_existing",
                operation_id,
                verified_bytes = length,
                "named_acquisition_observation"
            );
            Ok(Some(bytes))
        };
        {
            let _reader =
                acquire_artifact_path_read_lock_cancellable(cache_owner, path, cancellation)?;
            if let Some(bytes) = existing()? {
                return Ok(bytes);
            }
        }
        // Another process can publish between releasing the read lock and acquiring the writer.
        let _writer = acquire_artifact_path_lock_cancellable(cache_owner, path, cancellation)?;
        if let Some(bytes) = existing()? {
            return Ok(bytes);
        }
        cancellation.bail_if_cancelled()?;
        before_missing_effect()?;
        cancellation.bail_if_cancelled()?;
        acquisition_source = "network";
        network_request_attempts = 1_u64;
        tracing::info!(
            phase = "named_input.acquire",
            event = "network_request_started",
            operation_id,
            network_request_attempts,
            "named_acquisition_observation"
        );
        let mut response = client
            .get(url)
            .send()
            .wrap_err_with(|| format!("failed exact named request {url}"))?;
        cancellation.bail_if_cancelled()?;
        eyre::ensure!(
            response.status().is_success(),
            "exact named request failed: HTTP {}",
            response.status()
        );
        eyre::ensure!(
            response.content_length().is_none_or(|size| size <= maximum),
            "exact named response exceeds byte limit"
        );
        let mut bytes = Vec::new();
        (&mut response)
            .take(
                maximum
                    .checked_add(1)
                    .ok_or_else(|| eyre::eyre!("named response limit overflow"))?,
            )
            .read_to_end(&mut bytes)?;
        cancellation.bail_if_cancelled()?;
        eyre::ensure!(
            u64::try_from(bytes.len())? <= maximum,
            "exact named response exceeds byte limit"
        );
        observed_bytes = Some(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
        verify(&bytes)?;
        cancellation.bail_if_cancelled()?;
        before_missing_effect()?;
        cancellation.bail_if_cancelled()?;
        let temporary = write_unique_temp_file(path, &bytes)?;
        // Atomic create-if-missing cannot overwrite a non-cooperating writer.
        // A failed link leaves only our recovery temporary; no prior file is moved.
        cancellation.bail_if_cancelled()?;
        before_missing_effect()?;
        cancellation.bail_if_cancelled()?;
        fs::hard_link(&temporary, path)
            .wrap_err("named destination appeared or cannot be published without replacement")?;
        published = true;
        fs::remove_file(&temporary)?;
        tracing::info!(
            phase = "named_input.acquire",
            event = "network_published",
            operation_id,
            verified_bytes = observed_bytes.unwrap_or(0),
            "named_acquisition_observation"
        );
        Ok(bytes)
    })();
    let elapsed_us = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
    let outcome = if result.is_ok() { "success" } else { "error" };
    tracing::info!(
        phase = "named_input.acquire",
        event = "complete",
        operation_id,
        artifact_path = %path.display(),
        outcome,
        acquisition_source,
        completed_operations = 1_u64,
        network_request_attempts,
        published,
        elapsed_us,
        observed_bytes = observed_bytes.unwrap_or(0),
        observed_bytes_known = observed_bytes.is_some(),
        measurement = "wall_duration",
        nested = true,
        "named_acquisition_observation"
    );
    result
}

fn verify_named_download_bytes(
    bytes: &[u8],
    expected: &ContentHash,
    exact_size: Option<u64>,
) -> eyre::Result<()> {
    eyre::ensure!(
        exact_size.is_none_or(|size| u64::try_from(bytes.len()).ok() == Some(size)),
        "named frozen cache size mismatch; no repair performed"
    );
    eyre::ensure!(
        ContentHash::from_bytes(bytes, expected.algorithm) == *expected,
        "named frozen cache hash mismatch; no repair performed"
    );
    Ok(())
}

fn require_named_regular_file(path: &Path, metadata: &fs::Metadata) -> eyre::Result<()> {
    #[cfg(windows)]
    use std::os::windows::fs::MetadataExt as _;

    eyre::ensure!(
        metadata.is_file() && !metadata.file_type().is_symlink(),
        "named input is not a regular file: {}",
        path.display()
    );
    #[cfg(windows)]
    eyre::ensure!(
        metadata.file_attributes() & 0x400 == 0,
        "named input is a reparse point: {}",
        path.display()
    );
    Ok(())
}

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "Frozen grammar paths and role membership require exact case, not aliases."
)]
fn select_project_compile_grammars<'a>(
    owned_paths: impl IntoIterator<Item = &'a str>,
) -> eyre::Result<Vec<&'a str>> {
    let paths = owned_paths
        .into_iter()
        .filter(|path| path.starts_with("src/") && path.ends_with(".g4"))
        .collect::<BTreeSet<_>>();
    let baseline = [
        "src/main/antlr/sfml/SFML.g4",
        "src/main/antlr/toml/TomlLexer.g4",
        "src/main/antlr/toml/TomlParser.g4",
    ];
    let pair = [
        "src/main/antlr/antlr4/ANTLRv4Lexer.g4",
        "src/main/antlr/antlr4/ANTLRv4Parser.g4",
    ];
    eyre::ensure!(
        baseline.iter().all(|path| paths.contains(path)),
        "project lacks required baseline grammars"
    );
    eyre::ensure!(
        paths.contains(pair[0]) == paths.contains(pair[1]),
        "project requires the complete optional ANTLRv4 pair"
    );
    eyre::ensure!(
        paths
            .iter()
            .all(|path| baseline.contains(path) || pair.contains(path)),
        "project contains an unsupported owned grammar"
    );
    let mut result = baseline.into_iter().collect::<Vec<_>>();
    if paths.contains(pair[0]) {
        result.extend(pair);
    }
    Ok(result)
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
            drop(acquire_named_frozen_download(
                    None,
                    &token,
                    &client,
                    "https://never-contact.invalid/input",
                    &path,
                    &expected,
                    64,
                    Some(9),
                    || { eyre::bail!("fixture forbids missing-file acquisition effects"); },
                ).unwrap_err());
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
            || { eyre::bail!("fixture forbids missing-file acquisition effects"); },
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
