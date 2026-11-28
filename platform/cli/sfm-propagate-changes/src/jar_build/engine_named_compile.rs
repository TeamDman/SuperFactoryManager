// Included in the engine namespace after engine_model.rs.

#[path = "native_cache_root.rs"]
mod native_cache_root;

pub(crate) fn catalog_native_cache_path(repository: &Path, explicit: Option<&Path>) -> PathBuf {
    explicit.map_or_else(
        || dunce::simplified(repository).join("sfm-toolchain-data"),
        Path::to_path_buf,
    )
}

pub(crate) struct SelectedSourceCache {
    home: CacheHome,
    _owner: Arc<native_cache_root::NativeCacheRoot>,
}

impl SelectedSourceCache {
    pub(crate) fn home(&self) -> &CacheHome {
        &self.home
    }
}

pub(crate) fn select_source_cache(
    repository: &Path,
    explicit: Option<&Path>,
    cancellation: &CancellationToken,
) -> eyre::Result<SelectedSourceCache> {
    // Branch selectors obtain their worktree path from Git, which may use '/' on
    // Windows. The native cache guard requires the actual canonical spelling.
    let repository = dunce::canonicalize(repository)?;
    let path = catalog_native_cache_path(&repository, explicit);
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

pub(crate) fn select_branch_source_cache(
    branch: &cli::jar::BranchSelector,
    explicit: Option<&Path>,
    cancellation: &CancellationToken,
    app_home: &AppHome,
) -> eyre::Result<SelectedSourceCache> {
    let target = branch_targets::select_single_worktree_target(
        &branch.clone().into_query(app_home)?,
        app_home,
    )?;
    select_source_cache(target.worktree_path.as_path(), explicit, cancellation)
}

pub(crate) fn select_project_source_cache(
    project_root: &Path,
    explicit: Option<&Path>,
    cancellation: &CancellationToken,
) -> eyre::Result<SelectedSourceCache> {
    let (catalog, _) = source_projection::core_catalog::CoreCatalog::for_project(project_root)?;
    select_source_cache(&catalog.repo_root, explicit, cancellation)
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

pub(crate) fn preflight_named_cache_root(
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
pub(crate) struct NamedPinnedSdk {
    owner: Arc<native_cache_root::NativeCacheRoot>,
    repository: PathBuf,
    source_project: PathBuf,
    pin: toolchain_lockfile_schema::version::v4::JdkPinV4,
    artifact: toolchain_lockfile_schema::version::v4::JdkArtifactV4,
    home: PathBuf,
}

impl NamedPinnedSdk {
    pub(crate) fn home(&self) -> &Path {
        &self.home
    }

    pub(crate) fn cache_root(&self) -> &Path {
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

    pub(crate) fn recheck_lock(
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
pub(crate) enum SdkAvailability<'a> {
    InstallIfMissing,
    #[cfg_attr(not(windows), allow(dead_code))]
    ExistingOnly(Option<&'a [JdkPinV4]>),
}

pub(crate) fn select_named_pinned_sdk(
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
    tracing::info!(
        phase = "warm_sdk_acquire_image",
        elapsed_ms = image_started.elapsed().as_millis(),
        "warm_run_stage"
    );
    let preflight_started = Instant::now();
    native_cache_root::NativeCacheRoot::preflight_for_verified_pinned_sdk(
        root,
        repository,
        source_project,
        &mut image,
        pin,
        artifact,
    )?;
    tracing::info!(
        phase = "warm_sdk_root_preflight",
        elapsed_ms = preflight_started.elapsed().as_millis(),
        "warm_run_stage"
    );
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
    tracing::info!(
        phase = "warm_sdk_owner_capture",
        elapsed_ms = owner_started.elapsed().as_millis(),
        "warm_run_stage"
    );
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
    tracing::info!(
        phase = "warm_sdk_selection_recheck",
        elapsed_ms = final_started.elapsed().as_millis(),
        "warm_run_stage"
    );
    Ok(Some(selected))
}

#[cfg(all(test, windows))]
mod named_pinned_sdk_selection_tests {
    use super::*;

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
        let input = include_str!("../../../../minecraft/sfm-toolchain.lock.json");
        fs::write(&lockfile, input)?;
        let pins = crate::toolchain_lockfile_schema::read_jdk_pins(input)?
            .ok_or_else(|| eyre::eyre!("SDK fixture has no pins"))?;
        let crate::jdk::JdkSource::Pinned { pin, artifact } =
            crate::jdk::select_jdk_source(None, Some(&pins), 17, "windows-x64")?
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
            host: Default::default(),
            java_trust: Default::default(),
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

#[cfg(test)]
mod named_forge_compile_cohort_tests {
    use super::*;
    use crate::source_projection::catalog_owned_project::tests::Fixture;
    use crate::source_projection::core_inputs::authored_input_selector;
    use crate::source_projection::frozen_recipe_project::FrozenRecipeProject;
    use crate::source_projection::frozen_recipe_project::prepare_frozen_recipe_project;
    use crate::source_projection::projection_definition::SUPPORTED_TARGETS;

    #[derive(Facet)]
    struct Review {
        targets: Vec<ReviewRow>,
    }

    #[derive(Facet)]
    struct ReviewRow {
        target: String,
        recipe_id: String,
        source_lock: InputWitness,
        role_input_hashes: Vec<InputWitness>,
    }

    #[derive(Facet)]
    struct InputWitness {
        path: String,
    }

    const REVIEW: &str =
        include_str!("../../../../../docs/tasks/sfm-core-released-native-adapter-review.json");
    const REVIEW_SHA256: &str =
        "sha256:8b927a2b978715a6fc6ae1d0fd828a8a46b729a41a43a54897ca5e6cac313e21";
    const TARGETS: [&str; 4] = ["1.19.2", "1.19.4", "1.20", "1.20.1"];
    const TOOL_IDS: [&str; 8] = [
        "tool-installer-tools-1-2",
        "tool-installer-tools-1-3",
        "tool-forgeflower",
        "tool-mergetool-1-1-5",
        "tool-fart",
        "tool-diffpatch",
        "tool-access-transformers",
        "tool-specialsource",
    ];

    // These are independent reviewed consumer goldens, not derived from the
    // production selector or from permissive Maven/POM discovery.
    fn expected_tools(target: &str) -> Vec<&'static str> {
        let (installer, decompiler, merger, renamer) = match target {
            "1.19.2" => (
                "net.minecraftforge:installertools:1.3.0:fatjar",
                "net.minecraftforge:forgeflower:1.5.605.9",
                "net.minecraftforge:mergetool:1.1.5:fatjar",
                "net.minecraftforge:ForgeAutoRenamingTool:0.1.22:all",
            ),
            "1.19.4" => (
                "net.minecraftforge:installertools:1.3.0:fatjar",
                "net.minecraftforge:forgeflower:2.0.627.2",
                "net.minecraftforge:mergetool:1.1.5:fatjar",
                "net.minecraftforge:ForgeAutoRenamingTool:0.1.22:all",
            ),
            "1.20" => (
                "net.minecraftforge:installertools:1.3.2:fatjar",
                "net.minecraftforge:forgeflower:2.0.629.0",
                "net.minecraftforge:mergetool:1.1.7:fatjar",
                "net.minecraftforge:ForgeAutoRenamingTool:1.0.1:all",
            ),
            "1.20.1" => (
                "net.minecraftforge:installertools:1.3.2:fatjar",
                "net.minecraftforge:forgeflower:2.0.629.0",
                "net.minecraftforge:mergetool:1.1.7:fatjar",
                "net.minecraftforge:ForgeAutoRenamingTool:1.0.2:all",
            ),
            _ => panic!("unreviewed test target"),
        };
        vec![
            "net.minecraftforge:installertools:1.2.0:fatjar",
            installer,
            decompiler,
            merger,
            renamer,
            "net.minecraftforge:DiffPatch:2.0.12:all",
            "net.minecraftforge:accesstransformers:8.0.4:fatjar",
            "net.md-5:SpecialSource:1.11.0:shaded",
        ]
    }

    pub(super) fn fixture(target: &str) -> eyre::Result<(Fixture, usize, String, Vec<u8>)> {
        eyre::ensure!(
            crate::source_projection::provenance::sha256(REVIEW.as_bytes()) == REVIEW_SHA256,
            "review golden changed"
        );
        let recipe = facet_json::from_str::<Review>(
            &crate::source_projection::released_native_inputs::historical_configuration()?,
        )?
        .targets
        .into_iter()
        .find(|row| row.target == target)
        .ok_or_else(|| eyre::eyre!("reviewed target missing"))?;
        let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(3)
            .ok_or_else(|| eyre::eyre!("CLI crate must be below repository"))?;
        // This test module only reads these authored inputs. Share their parsed
        // snapshot, not any of the mutable temporary projects created below.
        let mut fixture = Fixture::new_for_target(target);
        let configuration =
            crate::source_projection::released_native_inputs::BUILD_CONFIGURATION_PATH;
        let destination = fixture.repository().join(configuration);
        fs::create_dir_all(destination.parent().unwrap())?;
        fs::copy(repository.join(configuration), destination)?;
        let raw_lock =
            crate::source_projection::core_release_project_role_fixtures::projected_test_lock(
                target, 2,
            )
            .to_vec();
        let wanted = std::iter::once(recipe.source_lock.path.clone())
            .chain(
                recipe
                    .role_input_hashes
                    .iter()
                    .map(|role| role.path.clone()),
            )
            .collect();
        let rendered = crate::source_projection::core_release_project_role_fixtures::release_project_role_outputs(target, &wanted)?;
        let mut roles = Vec::new();
        for (source, bytes) in rendered {
            let output = authored_input_selector(&source)?.to_owned();
            let template = output == "build.gradle";
            roles.push((output.clone(), output, bytes, template));
        }
        fixture.set_project_files_for(
            target,
            roles.iter().map(|(output, input, bytes, template)| {
                (output.as_str(), input.as_str(), bytes.as_slice(), *template)
            }),
        )?;
        let slot = SUPPORTED_TARGETS
            .iter()
            .position(|(candidate, _)| *candidate == target)
            .ok_or_else(|| eyre::eyre!("fixture slot missing"))?;
        Ok((fixture, slot, recipe.recipe_id, raw_lock))
    }

    pub(super) fn prepared(
        fixture: &Fixture,
        slot: usize,
        environment: &str,
        recipe_id: &str,
    ) -> eyre::Result<FrozenRecipeProject> {
        let key = Fixture::key(slot, environment);
        fixture.publish(&key);
        prepare_frozen_recipe_project(
            fixture.collect(&key)?.check_current()?,
            recipe_id,
            false,
            &BTreeMap::new(),
        )
    }

    #[test]
    fn exact_four_recipe_eight_context_consumer_matrix_preserves_pins_and_loader()
    -> eyre::Result<()> {
        for target in TARGETS {
            let (fixture, slot, recipe_id, raw_lock) = fixture(target)?;
            for environment in ["release", "dev"] {
                let project = prepared(&fixture, slot, environment, &recipe_id)?;
                validate_first_named_compile(&project)?;
                let recipe = named_forge_compile_recipe_for_project(&project)?;
                let functions = BTreeMap::new();
                let requests = named_forge_mcp_tool_coordinates(
                    recipe,
                    Some(recipe.mcp_coordinate),
                    &functions,
                    project.dependencies(),
                )?;
                assert_eq!(
                    requests
                        .iter()
                        .map(|(id, _, _)| id.0.as_str())
                        .collect::<Vec<_>>(),
                    TOOL_IDS,
                );
                assert_eq!(
                    requests
                        .iter()
                        .map(|(_, coordinate, _)| coordinate.to_string())
                        .collect::<Vec<_>>(),
                    expected_tools(target),
                );
                assert_eq!(
                    project.dependencies().raw_source_lock_bytes(),
                    raw_lock,
                    "consumer selection cannot rewrite the original lock",
                );
                let kind = named_forge_loader_kind(recipe);
                assert_eq!(
                    kind,
                    if target == "1.20.1" {
                        LoaderToolchainKind::ForgeGradleNeoForgeGroup
                    } else {
                        LoaderToolchainKind::ForgeGradleForge
                    },
                );
                assert_eq!(
                    project.receipt().ownership.projection_key,
                    Fixture::key(slot, environment),
                );
                project.recheck(false)?;
                assert!(project.recheck(true).is_err());
            }
        }
        Ok(())
    }

    #[test]
    fn declared_mcp_functions_confirm_exact_recipe_without_changing_order() -> eyre::Result<()> {
        for target in TARGETS {
            let (fixture, slot, recipe_id, _) = fixture(target)?;
            let project = prepared(&fixture, slot, "release", &recipe_id)?;
            let recipe = named_forge_compile_recipe_for_project(&project)?;
            let functions = named_forge_mcp_tool_recipes(recipe)
                .into_iter()
                .map(|(_, function, coordinate, _)| (function.to_owned(), coordinate.to_owned()))
                .collect::<BTreeMap<_, _>>();
            let named = named_forge_mcp_tool_coordinates(
                recipe,
                Some(recipe.mcp_coordinate),
                &functions,
                project.dependencies(),
            )?;
            let mcp = McpConfigPlan {
                artifact: ArtifactPlan {
                    id: ArtifactId::from("mcp-config"),
                    coordinate: Some(recipe.mcp_coordinate.to_owned()),
                    repository: None,
                    url: None,
                    cache_path: PathBuf::from("fixture-only/not-read.zip"),
                    sha1: None,
                    downloaded: false,
                    required_for: ArtifactPurpose::from("fixture"),
                    provenance: ArtifactProvenance {
                        schema_version: 1,
                        source: ArtifactSource::RemoteMaven,
                        coordinate: Some(recipe.mcp_coordinate.to_owned()),
                        repository: None,
                        url: None,
                        original_path: None,
                        source_relative_path: None,
                        source_git: None,
                        source_build: None,
                        hash: ContentHash::from_bytes(b"fixture", ContentHashAlgorithm::Blake3),
                    },
                },
                joined_steps: Vec::new(),
                function_coordinates: functions,
                function_count: 8,
                data_keys: Vec::new(),
                library_count: 0,
            };
            let mut legacy = Vec::new();
            add_mcp_tool_coordinates(&mut legacy, Some(&mcp))?;
            assert_eq!(
                named
                    .iter()
                    .map(|(id, coordinate, purpose)| (
                        id.0.as_str(),
                        coordinate.to_string(),
                        purpose.0.as_str()
                    ))
                    .collect::<Vec<_>>(),
                legacy
                    .iter()
                    .map(|(id, coordinate, purpose)| (
                        id.0.as_str(),
                        coordinate.to_string(),
                        purpose.0.as_str()
                    ))
                    .collect::<Vec<_>>(),
                "the original consumer IDs, function choices and order must agree",
            );
        }
        Ok(())
    }

    #[test]
    fn changed_function_refuses_even_when_another_original_pin_has_cached_bytes() -> eyre::Result<()>
    {
        let (fixture, slot, recipe_id, raw_lock) = fixture("1.20")?;
        let project = prepared(&fixture, slot, "release", &recipe_id)?;
        let recipe = named_forge_compile_recipe_for_project(&project)?;
        let cache = tempfile::tempdir()?;
        let cached = cache.path().join("original-other-tool.jar");
        let sentinel = b"existing cache sentinel; no tool bytes are consumed by this test";
        fs::write(&cached, sentinel)?;
        let changed = "net.minecraftforge:installertools:1.2.0:fatjar";
        project.dependencies().coordinate(changed, false)?;
        let functions = BTreeMap::from([("rename".to_owned(), changed.to_owned())]);
        let error = named_forge_mcp_tool_coordinates(
            recipe,
            Some(recipe.mcp_coordinate),
            &functions,
            project.dependencies(),
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("MCP function rename changed its original coordinate"));
        assert_eq!(fs::read(&cached)?, sentinel);
        assert_eq!(fs::read_dir(cache.path())?.count(), 1);
        assert_eq!(project.dependencies().raw_source_lock_bytes(), raw_lock);
        project.recheck(false)?;
        Ok(())
    }

    #[test]
    fn absent_pin_or_cross_recipe_mcp_refuses_without_fallback() -> eyre::Result<()> {
        let (fixture, slot, recipe_id, _) = fixture("1.19.4")?;
        let project = prepared(&fixture, slot, "release", &recipe_id)?;
        let recipe = named_forge_compile_recipe_for_project(&project)?;
        assert!(
            named_forge_mcp_tool_coordinates(
                recipe,
                Some("de.oceanlabs.mcp:mcp_config:1.19.2-20220805.130853@zip"),
                &BTreeMap::new(),
                project.dependencies(),
            )
            .is_err()
        );
        let mut missing = recipe;
        missing.renamer = "unrecorded:renamer:1";
        assert!(
            named_forge_mcp_tool_coordinates(
                missing,
                Some(recipe.mcp_coordinate),
                &BTreeMap::new(),
                project.dependencies(),
            )
            .is_err()
        );
        project.recheck(false)?;
        Ok(())
    }

    #[test]
    fn catalog_java_directory_spelling_preserves_the_checked_owner() -> eyre::Result<()> {
        let (fixture, slot, recipe, _) = fixture("1.19.2")?;
        let frozen = Arc::new(prepared(&fixture, slot, "release", &recipe)?);
        let original_receipt = frozen.receipt().clone();
        let canonical = frozen.project().project_root().to_path_buf();
        let identity = BuildProjectIdentity::Catalog {
            frozen: Arc::clone(&frozen),
        };
        let java_root = identity.minecraft_dir();
        assert_eq!(fs::canonicalize(&java_root)?, canonical);
        assert_eq!(frozen.receipt(), &original_receipt);
        identity.recheck()?;
        #[cfg(windows)]
        {
            use std::path::Component;
            use std::path::Prefix;
            assert!(
                matches!(
                    canonical.components().next(),
                    Some(Component::Prefix(prefix))
                        if matches!(prefix.kind(), Prefix::VerbatimDisk(_))
                ),
                "the original Windows prefix must exercise the reported failure"
            );
            assert!(matches!(
                java_root.components().next(),
                Some(Component::Prefix(prefix))
                    if matches!(prefix.kind(), Prefix::Disk(_))
            ));
            let output = java_root.join("build").join("mcp").join("output.jar");
            assert!(!output.display().to_string().starts_with(r"\\?\"));
        }
        Ok(())
    }

    #[test]
    fn legacy_worktree_java_directory_is_not_rewritten() {
        let root = PathBuf::from("legacy-worktree");
        let identity = BuildProjectIdentity::Worktree {
            branch: BranchName::from("1.19.2"),
            root: root.clone(),
        };
        assert_eq!(identity.minecraft_dir(), root.join("platform/minecraft"));
    }

    #[test]
    fn unsupported_recipes_and_changed_boundaries_refuse_before_any_cache_or_sdk()
    -> eyre::Result<()> {
        for target in [
            "1.20.2", "1.20.3", "1.20.4", "1.21.0", "1.21.1", "26.1.2", "unknown",
        ] {
            assert!(
                named_forge_compile_recipe(
                    target,
                    target,
                    "unreviewed",
                    "neogradle_userdev",
                    "net.neoforged:neoforge:unreviewed",
                    17,
                    17,
                )
                .is_err()
            );
        }
        let valid = [
            (
                "1.19.2",
                "forge_gradle_forge",
                "net.minecraftforge:forge:1.19.2-43.4.0",
            ),
            (
                "1.19.4",
                "forge_gradle_forge",
                "net.minecraftforge:forge:1.19.4-45.0.9",
            ),
            (
                "1.20",
                "forge_gradle_forge",
                "net.minecraftforge:forge:1.20-46.0.10",
            ),
            (
                "1.20.1",
                "forge_gradle_neoforge_group",
                "net.neoforged:forge:1.20.1-47.1.65",
            ),
        ];
        for (target, kind, coordinate) in valid {
            let recipe = format!("sfm:released-native-inputs/4.34.0/{target}@1");
            for (mc, id, loader, pin, release, jvm) in [
                ("different", recipe.as_str(), kind, coordinate, 17, 17),
                (target, "unreviewed", kind, coordinate, 17, 17),
                (
                    target,
                    recipe.as_str(),
                    "neogradle_userdev",
                    coordinate,
                    17,
                    17,
                ),
                (
                    target,
                    recipe.as_str(),
                    kind,
                    "net.minecraftforge:forge:1.19.4-45.0.42",
                    17,
                    17,
                ),
                (target, recipe.as_str(), kind, coordinate, 21, 17),
                (target, recipe.as_str(), kind, coordinate, 17, 21),
            ] {
                assert!(
                    named_forge_compile_recipe(target, mc, id, loader, pin, release, jvm,).is_err()
                );
            }
        }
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
        frozen: Arc<source_projection::frozen_recipe_project::FrozenRecipeProject>,
    },
    // Only the private command admission constructs this all-hit capability.
    // Its source consumers use retained bytes; misses cannot launch children.
    CatalogAdmitted {
        inputs: Arc<retained_compile_inputs::RetainedCompileInputs>,
    },
    Development {
        project: Arc<source_projection::catalog_owned_project::CatalogOwnedProject>,
        target: Arc<source_projection::native_project_target::NativeProjectTarget>,
    },
}

impl BuildProjectIdentity {
    fn named_project(
        &self,
    ) -> Option<&source_projection::frozen_recipe_project::FrozenRecipeProject> {
        match self {
            Self::Worktree { .. } | Self::Development { .. } => None,
            Self::Catalog { frozen } => Some(frozen),
            Self::CatalogAdmitted { inputs } => Some(inputs.project()),
        }
    }

    fn legacy_branch(&self) -> Option<&BranchName> {
        match self {
            Self::Worktree { branch, .. } => Some(branch),
            Self::Catalog { .. } | Self::CatalogAdmitted { .. } | Self::Development { .. } => None,
        }
    }

    fn repository_root(&self) -> &Path {
        match self {
            Self::Worktree { root, .. } => root,
            Self::Catalog { frozen } => frozen.project().repo_root(),
            Self::CatalogAdmitted { inputs } => inputs.project().project().repo_root(),
            Self::Development { project, .. } => project.repo_root(),
        }
    }

    fn minecraft_dir(&self) -> PathBuf {
        match self {
            Self::Worktree { root, .. } => root.join("platform/minecraft"),
            Self::Catalog { frozen } => {
                // Ownership keeps its canonical path in the frozen handle.
                // Java NIO tools reject Windows verbatim prefixes in arguments;
                // simplify only when dunce proves equivalent Win32 spelling.
                dunce::simplified(frozen.project().project_root()).to_path_buf()
            }
            Self::CatalogAdmitted { inputs } => {
                dunce::simplified(inputs.project().project().project_root()).to_path_buf()
            }
            Self::Development { project, .. } => {
                dunce::simplified(project.project_root()).to_path_buf()
            }
        }
    }

    fn retained_inputs(&self) -> Option<&retained_compile_inputs::RetainedCompileInputs> {
        match self {
            Self::CatalogAdmitted { inputs } => Some(inputs),
            _ => None,
        }
    }

    fn require_strict(&self, reason: &'static str) -> eyre::Result<()> {
        if self.retained_inputs().is_some() {
            return Err(all_hit_cache_miss::AllHitCacheMiss::new(reason).into());
        }
        Ok(())
    }

    fn recheck(&self) -> eyre::Result<()> {
        if let Some(inputs) = self.retained_inputs() {
            return inputs.recheck();
        }
        if let Some(project) = self.named_project() {
            project.recheck(false)?;
        }
        if let Self::Development { project, target } = self {
            target.recheck_with_project(project)?;
        }
        Ok(())
    }

    fn is_catalog_owned(&self) -> bool {
        !matches!(self, Self::Worktree { .. })
    }

    fn development_target(
        &self,
    ) -> Option<&source_projection::native_project_target::NativeProjectTarget> {
        match self {
            Self::Development { target, .. } => Some(target),
            Self::Worktree { .. } | Self::Catalog { .. } | Self::CatalogAdmitted { .. } => None,
        }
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
    fn named_project(
        &self,
    ) -> Option<&source_projection::frozen_recipe_project::FrozenRecipeProject> {
        self.identity.named_project()
    }

    fn repository_root(&self) -> &Path {
        self.identity.repository_root()
    }

    fn target_label(&self) -> String {
        match &self.identity {
            BuildProjectIdentity::Worktree { branch, .. } => branch.as_str().to_owned(),
            BuildProjectIdentity::Catalog { frozen } => {
                frozen.project().receipt().projection_key.clone()
            }
            BuildProjectIdentity::CatalogAdmitted { inputs } => {
                inputs.project().project().receipt().projection_key.clone()
            }
            BuildProjectIdentity::Development { target, .. } => {
                target.receipt.projection_key.clone()
            }
        }
    }

    fn recheck_named_inputs(&self) -> eyre::Result<()> {
        self.identity.recheck()
    }

    fn retained_inputs(&self) -> Option<&retained_compile_inputs::RetainedCompileInputs> {
        self.identity.retained_inputs()
    }

    fn require_strict(&self, reason: &'static str) -> eyre::Result<()> {
        self.identity.require_strict(reason)
    }

    fn before_named_acquisition(&self) -> eyre::Result<()> {
        self.recheck_named_inputs()?;
        self.require_strict("exact artifact acquisition")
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
        if let Some(project) = self.named_project() {
            self.recheck_named_inputs()?;
            let resolver = Resolver::new_prepared(
                self.maven_cache_dir.clone(),
                Arc::clone(project.dependencies()),
                false,
                cancellation.clone(),
            )?;
            Ok(resolver
                .with_cache_owner(self.cache_owner.clone())
                .with_build_environment(&self.host, &self.java_trust)
                .existing_only(self.retained_inputs().is_some()))
        } else {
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
            if self.identity.development_target().is_some() {
                resolver.require_immutable_catalog()
            } else {
                Ok(resolver)
            }
        }
    }

    fn parsed_dependencies(&self) -> eyre::Result<Vec<ParsedDependency>> {
        if let Some(project) = self.named_project() {
            self.recheck_named_inputs()?;
            prepared_parsed_dependencies(project.dependencies())
        } else {
            read_projected_dependencies(&self.lockfile_path)
        }
    }
}

fn prepared_parsed_dependencies(
    inputs: &source_projection::prepared_dependency_inputs::PreparedDependencyInputs,
) -> eyre::Result<Vec<ParsedDependency>> {
    use crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
    use crate::toolchain_lockfile_schema::version::v3::BundlePolicyV3;
    use crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3;
    inputs
        .dependencies()
        .iter()
        .map(|row| {
            Ok(ParsedDependency {
                configuration: row.configuration.clone(),
                // Keep original aliases and order; strict resolver binds the exact
                // resolved coordinate without live metadata or row merging.
                coordinate: MavenCoordinate::parse(&row.requested_coordinate)?,
                bundle: row.bundle.as_ref().map(|value| BundlePolicyV3 {
                    accepted_version_range: value.accepted_version_range.clone(),
                    artifact_version: value.artifact_version.clone(),
                    is_obfuscated: value.is_obfuscated,
                }),
                artifact_treatment: match row.artifact_treatment.as_str() {
                    "loader_managed_mod" => ArtifactTreatmentV3::LoaderManagedMod,
                    "plain" => ArtifactTreatmentV3::Plain,
                    other => eyre::bail!("unknown prepared artifact treatment {other}"),
                },
                data_run_policy: match row.data_run_policy.as_str() {
                    "include" => DataRunPolicyV3::Include,
                    "exclude" => DataRunPolicyV3::Exclude,
                    other => eyre::bail!("unknown prepared data-run policy {other}"),
                },
            })
        })
        .collect()
}

#[derive(Debug)]
pub(crate) struct NamedCompileOptions {
    pub(crate) host: MinecraftToolchainEnvironment,
    pub(crate) java_trust: super::JavaTrustConfig,
    pub(crate) cache_home: Option<CacheHome>,
    pub(crate) java_home: PathBuf,
    pub(crate) cache_root: Option<PathBuf>,
    pub(crate) pinned_sdk: Option<Arc<NamedPinnedSdk>>,
    pub(crate) isolated_project_cache: Option<String>,
    pub(crate) rebuild_shared_mcp: bool,
    pub(crate) explain_rebuild: bool,
    pub(crate) wait_for_build_lock: bool,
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

#[derive(Debug, Facet)]
pub(crate) struct NamedCompileReport {
    schema: String,
    scope: String,
    preparation: source_projection::frozen_recipe_project::FrozenRecipeProjectReceipt,
    java_release: u32,
    tool_jvm_major: u32,
    actual_sdk_identity: String,
    #[facet(proxy = JsonPath)]
    cache_dir: PathBuf,
    compilation: String,
    jar_packaging: String,
    execution: String,
    immutable_source_lock: bool,
}

/// First real native compile route. No branch selection, jar packaging or launch.
pub(crate) fn invoke_named_compile(
    project: source_projection::frozen_recipe_project::FrozenRecipeProject,
    options: &NamedCompileOptions,
    cancellation: &CancellationToken,
) -> eyre::Result<NamedCompileReport> {
    validate_first_named_compile(&project)?;
    let frozen = Arc::new(project);
    // The first slice covers Windows NeoForm compile only. Other routes retain
    // their existing strict input and compiler behavior.
    if cfg!(windows) && frozen.receipt().released_inputs.loader_kind == "neogradle_userdev" {
        let inputs = Arc::new(retained_compile_inputs::RetainedCompileInputs::admit(
            Arc::clone(&frozen),
        )?);
        let admitted = BuildProjectIdentity::CatalogAdmitted { inputs };
        return all_hit_or_strict_compile(
            &frozen,
            || invoke_named_compile_attempt(admitted, options, cancellation),
            || {
                invoke_named_compile_attempt(
                    BuildProjectIdentity::Catalog {
                        frozen: Arc::clone(&frozen),
                    },
                    options,
                    cancellation,
                )
            },
        );
    }
    frozen.recheck(false)?;
    let result = invoke_named_compile_attempt(
        BuildProjectIdentity::Catalog {
            frozen: Arc::clone(&frozen),
        },
        options,
        cancellation,
    )?;
    frozen.recheck(false)?;
    Ok(result)
}

fn all_hit_or_strict_compile<T>(
    frozen: &source_projection::frozen_recipe_project::FrozenRecipeProject,
    all_hit: impl FnOnce() -> eyre::Result<T>,
    strict: impl FnOnce() -> eyre::Result<T>,
) -> eyre::Result<T> {
    let result = match all_hit() {
        Ok(result) => result,
        Err(error)
            if error
                .downcast_ref::<all_hit_cache_miss::AllHitCacheMiss>()
                .is_some() =>
        {
            tracing::debug!(%error, "All-hit compile requires the strict compiler path");
            // The admitted plan has unwound. Re-admit the live source before
            // constructing a fresh strict plan that may launch build tools.
            frozen.recheck(false)?;
            strict()?
        }
        Err(error) => return Err(error),
    };
    // Neither a cached result nor a successful strict child establishes that
    // the command still describes the current source tree.
    frozen.recheck(false)?;
    Ok(result)
}

fn invoke_named_compile_attempt(
    identity: BuildProjectIdentity,
    options: &NamedCompileOptions,
    cancellation: &CancellationToken,
) -> eyre::Result<NamedCompileReport> {
    let derived_cache_root = selected_named_cache_owner(options, &identity, cancellation)?;
    let planning = NativePlanningOptions {
        cache_home: options.cache_home.clone(),
        host: options.host.clone(),
        java_trust: options.java_trust.clone(),
        output_name: None,
        reuse_named_candidate: false,
        derived_cache_root,
        pinned_sdk: options.pinned_sdk.clone(),
        isolated_project_cache: None,
        mode: BuildMode::Build,
        java_home: Some(options.java_home.clone()),
        refresh: false,
        allow_local_artifact_cache: false,
        artifact_sources: Vec::new(),
        require_portable_artifacts: true,
    };
    let plan = create_plan_for_project(&planning, &identity, cancellation)?;
    // The plan owns its identity clone. Consume the attempt's original here so
    // every scoped capability is discarded before a separate strict retry.
    drop(identity);
    plan.recheck_named_inputs()?;
    let artifact = format!("{} native compile cache", plan.target_label());
    let path = build_cache_lock_path(&plan);
    let _build_lock_ancestry = planning
        .derived_cache_root
        .as_deref()
        .map(|owner| owner.guard_artifact_parent(&path, cancellation))
        .transpose()?;
    let _lock = if options.wait_for_build_lock {
        ArtifactLock::acquire(&path, artifact)?
    } else {
        ArtifactLock::try_acquire(&path, artifact)?
            .ok_or_else(|| eyre::eyre!("named native compile cache is already locked"))?
    };
    plan.recheck_named_inputs()?;
    write_last_plan_output(&plan)?;
    execute_build(
        &plan,
        options.explain_rebuild,
        BuildTarget::Compile,
        cancellation,
    )?;
    let project = plan
        .named_project()
        .ok_or_else(|| eyre::eyre!("named compile lost its checked owner"))?;
    // Preserve the existing final source gate while the producer lock is held.
    project.recheck(false)?;
    // The enclosing command's final full currentness gate runs before this
    // report can be returned as success.
    Ok(NamedCompileReport {
        schema: "sfm:named_native_compile@1".to_owned(),
        scope: "real native main/gametest/datagen compile; no jar/launch/release parity claim"
            .to_owned(),
        preparation: project.receipt().clone(),
        java_release: plan.java_release,
        tool_jvm_major: plan.java.major_version,
        actual_sdk_identity: plan.java.cache_identity(),
        cache_dir: plan.cache_dir.clone(),
        compilation: "completed".to_owned(),
        jar_packaging: "not_performed".to_owned(),
        execution: "not_performed".to_owned(),
        immutable_source_lock: true,
    })
}

fn validate_first_named_compile(
    project: &source_projection::frozen_recipe_project::FrozenRecipeProject,
) -> eyre::Result<()> {
    if project.receipt().released_inputs.loader_kind == "neogradle_userdev" {
        return validate_named_neoform_compile(project);
    }
    named_forge_compile_recipe_for_project(project)?;
    Ok(())
}

#[derive(Clone, Copy, Debug)]
struct NamedForgeCompileRecipe {
    target: &'static str,
    loader_kind: &'static str,
    loader_coordinate: &'static str,
    mcp_coordinate: &'static str,
    forgeflower: &'static str,
    installer_bundle: &'static str,
    merger: &'static str,
    renamer: &'static str,
}

fn named_forge_compile_recipe(
    target: &str,
    minecraft_version: &str,
    recipe_id: &str,
    loader_kind: &str,
    loader_coordinate: &str,
    compiler_release: u16,
    tool_jvm_minimum: u16,
) -> eyre::Result<NamedForgeCompileRecipe> {
    let recipe = named_forge_recipe_for_target(target)?;
    eyre::ensure!(
        minecraft_version == recipe.target
            && recipe_id == format!("sfm:released-native-inputs/4.34.0/{}@1", recipe.target)
            && loader_kind == recipe.loader_kind
            && loader_coordinate == recipe.loader_coordinate
            && compiler_release == 17
            && tool_jvm_minimum == 17,
        "named Forge-family Compile must match its original released recipe, loader coordinate and compiler/tool boundary"
    );
    Ok(recipe)
}

fn named_forge_recipe_for_target(target: &str) -> eyre::Result<NamedForgeCompileRecipe> {
    Ok(match target {
        "1.19.2" => NamedForgeCompileRecipe {
            target: "1.19.2",
            loader_kind: "forge_gradle_forge",
            loader_coordinate: "net.minecraftforge:forge:1.19.2-43.4.0",
            mcp_coordinate: "de.oceanlabs.mcp:mcp_config:1.19.2-20220805.130853@zip",
            forgeflower: "net.minecraftforge:forgeflower:1.5.605.9",
            installer_bundle: "net.minecraftforge:installertools:1.3.0:fatjar",
            merger: "net.minecraftforge:mergetool:1.1.5:fatjar",
            renamer: "net.minecraftforge:ForgeAutoRenamingTool:0.1.22:all",
        },
        "1.19.4" => NamedForgeCompileRecipe {
            target: "1.19.4",
            loader_kind: "forge_gradle_forge",
            loader_coordinate: "net.minecraftforge:forge:1.19.4-45.0.9",
            mcp_coordinate: "de.oceanlabs.mcp:mcp_config:1.19.4-20230314.122934@zip",
            forgeflower: "net.minecraftforge:forgeflower:2.0.627.2",
            installer_bundle: "net.minecraftforge:installertools:1.3.0:fatjar",
            merger: "net.minecraftforge:mergetool:1.1.5:fatjar",
            renamer: "net.minecraftforge:ForgeAutoRenamingTool:0.1.22:all",
        },
        "1.20" => NamedForgeCompileRecipe {
            target: "1.20",
            loader_kind: "forge_gradle_forge",
            loader_coordinate: "net.minecraftforge:forge:1.20-46.0.10",
            mcp_coordinate: "de.oceanlabs.mcp:mcp_config:1.20-20230608.053357@zip",
            forgeflower: "net.minecraftforge:forgeflower:2.0.629.0",
            installer_bundle: "net.minecraftforge:installertools:1.3.2:fatjar",
            merger: "net.minecraftforge:mergetool:1.1.7:fatjar",
            renamer: "net.minecraftforge:ForgeAutoRenamingTool:1.0.1:all",
        },
        "1.20.1" => NamedForgeCompileRecipe {
            target: "1.20.1",
            loader_kind: "forge_gradle_neoforge_group",
            loader_coordinate: "net.neoforged:forge:1.20.1-47.1.65",
            mcp_coordinate: "de.oceanlabs.mcp:mcp_config:1.20.1-20230612.114412@zip",
            forgeflower: "net.minecraftforge:forgeflower:2.0.629.0",
            installer_bundle: "net.minecraftforge:installertools:1.3.2:fatjar",
            merger: "net.minecraftforge:mergetool:1.1.7:fatjar",
            renamer: "net.minecraftforge:ForgeAutoRenamingTool:1.0.2:all",
        },
        _ => eyre::bail!(
            "named native Compile currently supports only the exact released Forge-family recipes for 1.19.2, 1.19.4, 1.20 and 1.20.1; NeoForm, packaging, JUnit and launch remain separate gates"
        ),
    })
}

fn named_forge_compile_recipe_for_project(
    project: &source_projection::frozen_recipe_project::FrozenRecipeProject,
) -> eyre::Result<NamedForgeCompileRecipe> {
    let receipt = project.receipt();
    let released = &receipt.released_inputs;
    eyre::ensure!(
        receipt.ownership.target_id == released.target_id
            && receipt.ownership.minecraft_version == released.minecraft_version,
        "named Forge-family Compile lost its exact catalog/recipe target identity"
    );
    let recipe = named_forge_compile_recipe(
        &receipt.ownership.target_id,
        &receipt.ownership.minecraft_version,
        &released.recipe_id,
        &released.loader_kind,
        &released.loader_coordinate,
        receipt.compiler_release,
        receipt.tool_jvm_minimum,
    )?;
    // Validate all original coordinates before cache creation or acquisition.
    // This does not substitute a missing pin with a legacy 1.19.2 default.
    let inputs = project.dependencies();
    // The base loader coordinate is the recipe identity, not a bare JAR request.
    // The original locks pin its three actual component artifacts instead.
    for classifier in ["userdev", "sources", "universal"] {
        inputs.coordinate(&format!("{}:{classifier}", recipe.loader_coordinate), false)?;
    }
    inputs.coordinate(recipe.mcp_coordinate, false)?;
    for (_, _, coordinate, _) in named_forge_mcp_tool_recipes(recipe) {
        inputs.coordinate(coordinate, false)?;
    }
    Ok(recipe)
}

fn named_forge_loader_kind(recipe: NamedForgeCompileRecipe) -> LoaderToolchainKind {
    if recipe.target == "1.20.1" {
        LoaderToolchainKind::ForgeGradleNeoForgeGroup
    } else {
        LoaderToolchainKind::ForgeGradleForge
    }
}

// Keep the existing consumer order and IDs. The explicit per-recipe inputs are
// all original locked coordinates; MCP declarations may confirm them, never
// silently select an alternative coordinate or a newer fallback.
fn named_forge_mcp_tool_recipes(
    recipe: NamedForgeCompileRecipe,
) -> [(&'static str, &'static str, &'static str, &'static str); 8] {
    [
        (
            "tool-installer-tools-1-2",
            "mergeMappings",
            "net.minecraftforge:installertools:1.2.0:fatjar",
            "MCPConfig MERGE_MAPPING function",
        ),
        (
            "tool-installer-tools-1-3",
            "bundleExtractJar",
            recipe.installer_bundle,
            "MCPConfig server bundle extraction",
        ),
        (
            "tool-forgeflower",
            "decompile",
            recipe.forgeflower,
            "MCPConfig decompile function",
        ),
        (
            "tool-mergetool-1-1-5",
            "merge",
            recipe.merger,
            "MCPConfig client/server merge function",
        ),
        (
            "tool-fart",
            "rename",
            recipe.renamer,
            "MCPConfig rename and jar remapping",
        ),
        (
            "tool-diffpatch",
            "patch",
            "net.minecraftforge:DiffPatch:2.0.12:all",
            "MCPConfig and Forge source patch application",
        ),
        (
            "tool-access-transformers",
            "accessTransformers",
            "net.minecraftforge:accesstransformers:8.0.4:fatjar",
            "Forge access transformer application",
        ),
        (
            "tool-specialsource",
            "reobfuscate",
            "net.md-5:SpecialSource:1.11.0:shaded",
            "Forge-style jar reobfuscation",
        ),
    ]
}

fn named_forge_mcp_tool_coordinates(
    recipe: NamedForgeCompileRecipe,
    mcp_coordinate: Option<&str>,
    functions: &BTreeMap<String, String>,
    inputs: &source_projection::prepared_dependency_inputs::PreparedDependencyInputs,
) -> eyre::Result<Vec<(ArtifactId, MavenCoordinate, ArtifactPurpose)>> {
    eyre::ensure!(
        inputs.receipt().target_id == recipe.target
            && inputs.receipt().minecraft_version == recipe.target
            && inputs.receipt().recipe_id
                == format!("sfm:released-native-inputs/4.34.0/{}@1", recipe.target)
            && mcp_coordinate == Some(recipe.mcp_coordinate),
        "named Forge MCP consumers must belong to the exact prepared target recipe and original MCP pin"
    );
    inputs.coordinate(recipe.mcp_coordinate, false)?;
    let mut result = Vec::new();
    for (id, function, expected, purpose) in named_forge_mcp_tool_recipes(recipe) {
        if let Some(recorded) = functions.get(function) {
            eyre::ensure!(
                recorded == expected,
                "named Forge MCP function {function} changed its original coordinate: expected {expected}, got {recorded}; cached bytes cannot authorize a substitute"
            );
        }
        inputs.coordinate(expected, false)?;
        result.push((
            ArtifactId::from(id),
            MavenCoordinate::parse(expected)?,
            ArtifactPurpose::from(purpose),
        ));
    }
    Ok(result)
}

fn add_named_forge_mcp_tool_coordinates(
    coordinates: &mut Vec<(ArtifactId, MavenCoordinate, ArtifactPurpose)>,
    project: &source_projection::frozen_recipe_project::FrozenRecipeProject,
    mcp_config: Option<&McpConfigPlan>,
) -> eyre::Result<()> {
    let recipe = named_forge_compile_recipe_for_project(project)?;
    let mcp = mcp_config
        .ok_or_else(|| eyre::eyre!("named Forge-family Compile requires its original MCPConfig"))?;
    coordinates.extend(named_forge_mcp_tool_coordinates(
        recipe,
        mcp.artifact.coordinate.as_deref(),
        &mcp.function_coordinates,
        project.dependencies(),
    )?);
    Ok(())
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

fn resolve_frozen_minecraft_plan(
    cache_owner: Option<&native_cache_root::NativeCacheRoot>,
    target: &BuildProjectIdentity,
    minecraft_cache: &Path,
    client: &Client,
    cancellation: &CancellationToken,
) -> eyre::Result<MinecraftPlan> {
    use authenticated_minecraft_inputs::MinecraftCompileDownload as Role;

    target.recheck()?;
    let project = target
        .named_project()
        .ok_or_else(|| eyre::eyre!("frozen plan lost owner"))?;
    let receipt = &project.receipt().released_inputs;
    let hash = ContentHash::parse(&receipt.direct_version_json_hash)
        .map_err(|error| eyre::eyre!(error))?;
    let path = frozen_version_metadata_path(
        minecraft_cache,
        &receipt.minecraft_version,
        &receipt.direct_version_json_url,
    )?;
    let raw = acquire_named_frozen_download(
        cache_owner,
        cancellation,
        client,
        &receipt.direct_version_json_url,
        &path,
        &hash,
        16 * 1024 * 1024,
        None,
        || {
            target.recheck()?;
            target.require_strict("exact version metadata acquisition")
        },
    )?;
    let inputs = authenticated_minecraft_inputs::authenticate_version_json(project, &raw)?;
    let (client_mappings_url, server_mappings_url) = inputs.compile_mapping_urls()?;
    let artifact = plain_artifact(
        ArtifactId::from("minecraft-version-json"),
        &receipt.direct_version_json_url,
        path,
        ArtifactPurpose::from("exact frozen Minecraft libraries and downloads"),
    )?;
    Ok(MinecraftPlan {
        version_manifest: None,
        version_json: artifact,
        client_jar_url: inputs.download(Role::ClientJar)?.url().to_owned(),
        server_jar_url: inputs.download(Role::ServerJar)?.url().to_owned(),
        client_mappings_url,
        server_mappings_url,
        libraries_count: inputs.libraries().count(),
        authenticated_inputs: Some(inputs),
    })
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

pub(crate) fn prepare_named_frozen_recipe_project(
    project: source_projection::catalog_owned_project::CatalogOwnedProject,
    recipe: &str,
    cache_home: Option<&CacheHome>,
) -> eyre::Result<source_projection::frozen_recipe_project::FrozenRecipeProject> {
    source_projection::frozen_recipe_project::prepare_frozen_recipe_project_with_witness_loader(
        project,
        recipe,
        false,
        |requirements| load_application_exact_byte_witnesses(requirements, cache_home),
    )
}

fn load_application_exact_byte_witnesses(
    requirements: &[ReleasedExactByteRequirement],
    cache_home: Option<&CacheHome>,
) -> eyre::Result<BTreeMap<usize, Vec<u8>>> {
    let cache_home = cache_home.ok_or(CacheHomeRequired)?;
    load_named_exact_byte_witnesses(
        requirements,
        &common_toolchain_cache_dir(cache_home).join("maven"),
    )
}

fn load_named_exact_byte_witnesses(
    requirements: &[ReleasedExactByteRequirement],
    maven_cache: &Path,
) -> eyre::Result<BTreeMap<usize, Vec<u8>>> {
    // Read-only canonical cache inputs, never caller-provided artifact paths,
    // source-build discovery, downloads, weak metadata or substituted versions.
    const MAXIMUM: u64 = 128 * 1024 * 1024;
    let mut witnesses = BTreeMap::new();
    let mut total = 0u64;
    if requirements.is_empty() {
        return Ok(witnesses);
    }
    let cache_root = source_projection::candidate_lock::checked_directory(maven_cache)?;
    for requirement in requirements {
        let coordinate = MavenCoordinate::parse(&requirement.coordinate)?;
        let path = maven_cache_path_for(&cache_root, &coordinate);
        let relative = path
            .strip_prefix(&cache_root)?
            .to_str()
            .ok_or_else(|| eyre::eyre!("non-UTF-8 frozen witness coordinate path"))?
            .replace('\\', "/");
        let checked = source_projection::candidate_lock::checked_file(&cache_root, &relative)
            .wrap_err_with(|| {
                format!(
                    "missing or unsafe canonical exact-byte witness for {}",
                    requirement.coordinate
                )
            })?;
        let bytes = read_named_authenticated_file(&checked, MAXIMUM - total)?;
        total += u64::try_from(bytes.len())?;
        eyre::ensure!(
            witnesses
                .insert(requirement.artifact_index, bytes)
                .is_none(),
            "duplicate frozen exact-byte requirement"
        );
    }
    Ok(witnesses)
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

    #[test]
    #[ignore = "requires explicit opt-in to the existing canonical frozen 26.1.2 artifact; no acquisition"]
    fn named_canonical_26_witness_prepares_exact_frozen_project() -> eyre::Result<()> {
        eyre::ensure!(
            std::env::var("SFM_VERIFY_CANONICAL_RELEASED_26_WITNESS").as_deref() == Ok("1"),
            "explicit canonical witness verification opt-in required"
        );
        let cache_home = CacheHome(PathBuf::from(
            std::env::var_os(crate::paths::APP_CACHE_ENV_VAR).ok_or_else(|| {
                eyre::eyre!(
                    "Set SFM_PROPAGATE_CHANGES_CACHE explicitly for this canonical witness test"
                )
            })?,
        ));
        let (_fixture, project) =
            super::super::nfrt_launch_contract::tests::project_fixture_with_witness_loader(
                "26.1.2",
                "release",
                |requirements| {
                    eyre::ensure!(
                        requirements.len() == 1
                            && requirements[0].artifact_index == 18
                            && requirements[0].coordinate == "mekanism:Mekanism:26.1.2-10.8.0.86"
                            && requirements[0].original_content_hash
                                == "blake3:fa5d96536fb3195b1a113d1d9e30695927d76378",
                        "original 26 witness boundary changed"
                    );
                    load_named_exact_byte_witnesses(
                        requirements,
                        &common_toolchain_cache_dir(&cache_home).join("maven"),
                    )
                },
            )?;
        validate_named_neoform_compile(&project)?;
        validate_named_package_project(&project)?;
        project.recheck(false)?;
        assert!(
            project
                .receipt()
                .released_inputs
                .exact_bytes_verified
                .contains_key(&18)
        );
        assert_eq!(project.receipt().native_compilation, "not_performed");
        Ok(())
    }

    #[test]
    fn named_exact_witness_loader_is_canonical_read_only_and_missing_closed() -> eyre::Result<()> {
        let directory = tempfile::tempdir()?;
        let absent = directory.path().join("absent-cache");
        assert!(load_named_exact_byte_witnesses(&[], &absent)?.is_empty());
        assert!(!absent.exists());
        let requirement = ReleasedExactByteRequirement {
            artifact_index: 18,
            coordinate: "fixture:artifact:1".to_owned(),
            original_content_hash: "not-verified-by-the-IO-loader".to_owned(),
            source_commit: "fixture-source-commit".to_owned(),
            source_build_sha256: "fixture-source-build".to_owned(),
        };
        assert!(
            load_named_exact_byte_witnesses(std::slice::from_ref(&requirement), directory.path())
                .is_err()
        );
        let canonical = maven_cache_path_for(
            directory.path(),
            &MavenCoordinate::parse(&requirement.coordinate)?,
        );
        fs::create_dir_all(canonical.parent().unwrap())?;
        fs::write(&canonical, b"exact fixture bytes")?;
        let witnesses =
            load_named_exact_byte_witnesses(std::slice::from_ref(&requirement), directory.path())?;
        assert_eq!(witnesses[&18], b"exact fixture bytes");
        assert_eq!(fs::read(&canonical)?, b"exact fixture bytes");
        let mut other = requirement.clone();
        other.coordinate = "fixture:artifact:2".to_owned();
        assert!(load_named_exact_byte_witnesses(&[other], directory.path()).is_err());
        assert!(
            load_named_exact_byte_witnesses(&[requirement.clone(), requirement], directory.path())
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn frozen_witnesses_require_shared_cache_and_do_not_use_native_cache() -> eyre::Result<()> {
        let directory = tempfile::tempdir()?;
        let application = CacheHome(directory.path().join("application"));
        let native = CacheHome(directory.path().join("native"));
        let requirement = ReleasedExactByteRequirement {
            artifact_index: 18,
            coordinate: "fixture:artifact:1".to_owned(),
            original_content_hash: "verified-by-frozen-admission".to_owned(),
            source_commit: "fixture-commit".to_owned(),
            source_build_sha256: "fixture-build".to_owned(),
        };
        let Err(error) = load_application_exact_byte_witnesses(&[], None) else {
            eyre::bail!("missing application cache must retain its typed requirement");
        };
        assert!(error.downcast_ref::<CacheHomeRequired>().is_some());
        assert!(load_application_exact_byte_witnesses(&[], Some(&application))?.is_empty());
        assert!(!application.exists());
        let coordinate = MavenCoordinate::parse(&requirement.coordinate)?;
        let native_path = maven_cache_path_for(
            &common_toolchain_cache_dir(&native).join("maven"),
            &coordinate,
        );
        fs::create_dir_all(
            native_path
                .parent()
                .ok_or_else(|| eyre::eyre!("fixture has no parent"))?,
        )?;
        fs::write(&native_path, b"native bytes")?;
        assert!(
            load_application_exact_byte_witnesses(
                std::slice::from_ref(&requirement),
                Some(&application)
            )
            .is_err()
        );
        assert!(!application.exists());
        let canonical = maven_cache_path_for(
            &common_toolchain_cache_dir(&application).join("maven"),
            &coordinate,
        );
        fs::create_dir_all(
            canonical
                .parent()
                .ok_or_else(|| eyre::eyre!("fixture has no parent"))?,
        )?;
        fs::write(&canonical, b"canonical bytes")?;
        let witnesses = load_application_exact_byte_witnesses(&[requirement], Some(&application))?;
        assert_eq!(witnesses[&18], b"canonical bytes");
        assert_eq!(fs::read(native_path)?, b"native bytes");
        Ok(())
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
        assert!(read_named_authenticated_file(&path, 12).is_err());
        assert!(read_named_authenticated_file(&path, u64::MAX).is_err());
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
        assert!(select_project_compile_grammars(baseline.iter().take(2).copied()).is_err());
        complete.pop();
        assert!(select_project_compile_grammars(complete).is_err());
        let mut unexpected = baseline.to_vec();
        unexpected.push("src/main/antlr/new/Unreviewed.g4");
        assert!(select_project_compile_grammars(unexpected).is_err());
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
            assert!(
                acquire_named_frozen_download(
                    None,
                    &token,
                    &client,
                    "https://never-contact.invalid/input",
                    &path,
                    &expected,
                    64,
                    Some(9),
                    || eyre::bail!("fixture forbids missing-file acquisition effects"),
                )
                .is_err()
            );
            assert_eq!(fs::read(&path)?, bytes);
            assert_eq!(fs::read(&bad_sibling)?, b"prior recovery");
            let files = fs::read_dir(directory.path())?
                .map(|entry| entry.map(|item| item.path()))
                .collect::<std::io::Result<Vec<_>>>()?;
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
            || eyre::bail!("fixture forbids missing-file acquisition effects"),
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
