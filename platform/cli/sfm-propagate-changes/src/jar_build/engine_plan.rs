fn resolve_build_targets(options: &BuildOptions) -> eyre::Result<Vec<WorktreeTarget>> {
    select_required_worktree_targets(options.worktree_query()?, &options.app_home)
}

fn common_toolchain_cache_dir(cache_home: &CacheHome) -> PathBuf {
    cache_home.0.join("minecraft-toolchain")
}

// A selected native root owns both immutable downloads and derived outputs.
// Branch-worktree adapters use the invocation-selected default cache;
// catalog entry points select their checkout root before reaching this planner.
fn selected_common_toolchain_cache_dir(
    root: Option<&native_cache_root::NativeCacheRoot>,
    cache_home: Option<&CacheHome>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<PathBuf> {
    let Some(root) = root else {
        let cache_home = cache_home.ok_or(CacheHomeRequired)?;
        return Ok(common_toolchain_cache_dir(cache_home));
    };
    for relative in [
        "minecraft-toolchain/maven",
        "minecraft-toolchain/minecraft/versions",
        "minecraft-toolchain/minecraft/assets",
        "minecraft-toolchain/minecraft/libraries",
        "minecraft-toolchain/jbrsdk",
    ] {
        root.prepare_directory(relative, cancellation_token)?;
    }
    Ok(root.path().join("minecraft-toolchain"))
}

#[cfg(all(test, windows))]
mod selected_common_cache_tests {
    use super::*;
    use std::net::Ipv4Addr;
    use std::net::TcpListener;
    use std::thread;
    use std::time::Duration;
    use std::time::Instant;

    #[test]
    fn explicit_native_root_guards_downloads_and_outputs_under_one_owner() -> eyre::Result<()> {
        let fixture = tempfile::tempdir()?;
        let repository = fixture.path().join("repository");
        let project = repository.join("platform/minecraft/projections/dev/mc-1.19.2");
        let other_project = repository.join("platform/minecraft/projections/extended/mc-1.19.2");
        let java = fixture.path().join("sdk");
        fs::create_dir_all(&project)?;
        fs::create_dir_all(&other_project)?;
        fs::create_dir(&java)?;
        let logical = repository.join("sfm-toolchain-data");
        let cancellation = CancellationToken::new();
        let owner = native_cache_root::NativeCacheRoot::acquire(
            &logical,
            &repository,
            &project,
            &java,
            &cancellation,
        )?;
        let common = selected_common_toolchain_cache_dir(Some(&owner), None, &cancellation)?;
        assert_eq!(common, logical.join("minecraft-toolchain"));
        assert!(common.join("maven").is_dir());
        assert!(common.join("minecraft/versions").is_dir());
        assert!(common.join("minecraft/assets").is_dir());
        assert!(!project.join("build/sfm-toolchain/maven").exists());
        let other_owner = native_cache_root::NativeCacheRoot::acquire(
            &logical,
            &repository,
            &other_project,
            &java,
            &cancellation,
        )?;
        let other_common =
            selected_common_toolchain_cache_dir(Some(&other_owner), None, &cancellation)?;
        assert_eq!(other_common, common);
        let shared = common.join("maven/org/example/fixture.jar");
        let bytes = b"one checked fixture artifact";
        let expected = ContentHash::from_bytes(bytes, ContentHashAlgorithm::Sha1);
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let address = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let server = thread::spawn(move || -> eyre::Result<()> {
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        eyre::ensure!(Instant::now() < deadline, "fixture HTTP accept timed out");
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => return Err(error.into()),
                }
            };
            stream.set_nonblocking(false)?;
            stream.set_read_timeout(Some(Duration::from_secs(3)))?;
            stream.set_write_timeout(Some(Duration::from_secs(3)))?;
            let mut request = [0_u8; 4096];
            eyre::ensure!(stream.read(&mut request)? > 0, "empty fixture request");
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            )?;
            stream.write_all(bytes)?;
            Ok(())
        });
        let client = reqwest::blocking::Client::builder().no_proxy().build()?;
        let url = format!("http://{address}/fixture.jar");
        let first = acquire_named_frozen_download(
            Some(&owner),
            &cancellation,
            &client,
            &url,
            &shared,
            &expected,
            bytes.len() as u64,
            Some(bytes.len() as u64),
            || Ok(()),
        )?;
        server.join().expect("fixture HTTP thread panicked")?;
        let cached = other_common.join("maven/org/example/fixture.jar");
        let second = acquire_named_frozen_download_verified(
            Some(&other_owner),
            &cancellation,
            &client,
            "http://127.0.0.1:1/no-second-request",
            &cached,
            bytes.len() as u64,
            |actual| {
                let reader = ArtifactReadLock::try_acquire(
                    artifact_lock_path(&cached)?,
                    "parallel fixture reader",
                )?;
                eyre::ensure!(
                    reader.is_some(),
                    "a verified cache hit must admit concurrent readers"
                );
                verify_named_download_bytes(actual, &expected, Some(bytes.len() as u64))
            },
            || eyre::bail!("second owner unexpectedly attempted a missing download"),
        )?;
        assert_eq!(first, bytes);
        assert_eq!(second, bytes);
        assert_eq!(
            fs::read(other_common.join("maven/org/example/fixture.jar"))?,
            bytes
        );
        let blocked_parent = common.join("minecraft/assets/indexes");
        fs::write(
            &blocked_parent,
            b"unexpected file in place of index directory",
        )?;
        let blocked_index = blocked_parent.join("fixture.json");
        assert!(
            acquire_named_frozen_download(
                Some(&owner),
                &cancellation,
                &client,
                "http://127.0.0.1:1/no-request",
                &blocked_index,
                &expected,
                bytes.len() as u64,
                Some(bytes.len() as u64),
                || eyre::bail!("unsafe parent unexpectedly reached acquisition"),
            )
            .is_err()
        );
        assert_eq!(
            fs::read(&blocked_parent)?,
            b"unexpected file in place of index directory"
        );
        assert!(!blocked_index.exists());
        assert_ne!(
            owner.prepare_directory("projects/dev", &cancellation)?,
            other_owner.prepare_directory("projects/extended", &cancellation)?
        );
        let cache_home = CacheHome(fixture.path().join("application-cache"));
        assert_eq!(
            selected_common_toolchain_cache_dir(None, Some(&cache_home), &cancellation)?,
            common_toolchain_cache_dir(&cache_home)
        );
        assert!(selected_common_toolchain_cache_dir(None, None, &cancellation).is_err());
        Ok(())
    }
}

#[tracing::instrument(
    level = "info",
    skip_all,
    fields(
        selection = ?options.selection,
        target = %target.branch,
        refresh = options.refresh,
        allow_local_artifact_cache = options.allow_local_artifact_cache,
        require_portable_artifacts = options.require_portable_artifacts,
    )
)]
fn create_plan_for_target(
    options: &BuildOptions,
    target: &WorktreeTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<BuildPlan> {
    eyre::ensure!(
        options.cache_root.is_none(),
        "--cache-root requires a catalog projection, not a branch worktree"
    );
    let identity = BuildProjectIdentity::Worktree {
        branch: target.branch.clone(),
        root: target.worktree_path.as_path().to_path_buf(),
    };
    create_plan_for_project(
        &NativePlanningOptions::from(options),
        &identity,
        cancellation_token,
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "The planner is a single orchestration pass over project inputs."
)]
fn create_plan_for_project(
    options: &NativePlanningOptions,
    target: &BuildProjectIdentity,
    cancellation_token: &CancellationToken,
) -> eyre::Result<BuildPlan> {
    eyre::ensure!(
        options.derived_cache_root.is_none() || target.is_catalog_owned(),
        "Derived cache override requires an exact catalog-owned compile"
    );
    if let Some(selected) = &options.pinned_sdk {
        eyre::ensure!(
            options.derived_cache_root.as_ref().map(|root| root.path())
                == Some(selected.cache_root())
                && options.java_home.as_deref() == Some(selected.home()),
            "Pinned native SDK does not match the planned root and home"
        );
        selected.recheck(cancellation_token)?;
    }
    eyre::ensure!(
        options.isolated_project_cache.is_none()
            || (options.derived_cache_root.is_some() && target.development_target().is_some()),
        "isolated project cache requires a guarded development projection"
    );
    target.recheck()?;
    cancellation_token.bail_if_cancelled()?;
    let (worktree_path, minecraft_dir, properties_path) = {
        let _span = tracing::debug_span!("plan_resolve_project_paths").entered();
        let worktree_path = target.repository_root().to_path_buf();
        let minecraft_dir = target.minecraft_dir();
        let properties_path = minecraft_dir.join("gradle.properties");
        (worktree_path, minecraft_dir, properties_path)
    };
    let properties = {
        let _span = tracing::debug_span!("plan_read_properties").entered();
        if let Some(inputs) = target.retained_inputs() {
            inputs.properties()?
        } else {
            read_properties(&properties_path)?
        }
    };

    let (
        minecraft_version,
        loader_version,
        mapping_channel,
        mapping_version,
        mod_name,
        mod_version,
    ) = {
        let _span = tracing::debug_span!("plan_read_project_settings").entered();
        let minecraft_version = required_property(&properties, "minecraft_version")?;
        let loader_version = required_property(&properties, "neo_version")?;
        let (mapping_channel, mapping_version) =
            resolve_mapping_settings(&properties, minecraft_version);
        let mod_name = required_property(&properties, "mod_name")?;
        let mod_version = required_property(&properties, "mod_version")?;
        (
            minecraft_version,
            loader_version,
            mapping_channel,
            mapping_version,
            mod_name,
            mod_version,
        )
    };
    let warnings = Vec::new();

    let (
        gradle_output_jar,
        rust_output_jar,
        mut cache_dir,
        common_cache_dir,
        mut state_dir,
        maven_cache_dir,
        minecraft_cache_dir,
        minecraft_version_cache_dir,
        minecraft_assets_dir,
        minecraft_libraries_dir,
        lockfile_path,
    ) = {
        let _span = tracing::debug_span!("plan_compute_cache_paths").entered();
        let gradle_output_jar =
            gradle_output_jar_path(&minecraft_dir, mod_name, minecraft_version, mod_version);
        let default_output =
            rust_output_jar_path(&minecraft_dir, mod_name, minecraft_version, mod_version);
        let rust_output_jar = match options.output_name.as_deref() {
            Some(name) => {
                let output = fresh_jar_output::resolve(
                    &minecraft_dir,
                    name,
                    &default_output,
                    &gradle_output_jar,
                )?;
                if !options.reuse_named_candidate
                    || !existing_named_candidate(&minecraft_dir, &output)?
                {
                    fresh_jar_output::FreshJarOutput::prepare(&minecraft_dir, &output)?;
                }
                output
            }
            None => default_output,
        };
        let cache_dir = if let Some(root) = &options.derived_cache_root {
            root.path().join("projects")
        } else if let Some(project) = target.named_project() {
            minecraft_dir.join(project.receipt().preparation_cache_relative_path()?)
        } else if let Some(development) = target.development_target() {
            dunce::simplified(&development.cache_dir).to_path_buf()
        } else {
            minecraft_dir.join("build").join("sfm-toolchain")
        };
        let common_cache_dir = selected_common_toolchain_cache_dir(
            options.derived_cache_root.as_deref(),
            options.cache_home.as_ref(),
            cancellation_token,
        )?;
        let state_dir = cache_dir.join("state");
        let maven_cache_dir = common_cache_dir.join("maven");
        let minecraft_cache_dir = common_cache_dir.join("minecraft");
        let minecraft_version_cache_dir =
            minecraft_cache_dir.join("versions").join(minecraft_version);
        let minecraft_assets_dir = minecraft_cache_dir.join("assets");
        let minecraft_libraries_dir = minecraft_cache_dir.join("libraries");
        let lockfile_path = minecraft_dir.join("sfm-toolchain.lock.json");
        (
            gradle_output_jar,
            rust_output_jar,
            cache_dir,
            common_cache_dir,
            state_dir,
            maven_cache_dir,
            minecraft_cache_dir,
            minecraft_version_cache_dir,
            minecraft_assets_dir,
            minecraft_libraries_dir,
            lockfile_path,
        )
    };
    if !target.is_catalog_owned() {
        let _span = tracing::debug_span!("plan_create_cache_dirs").entered();
        fs::create_dir_all(&state_dir)?;
        fs::create_dir_all(&maven_cache_dir)?;
        fs::create_dir_all(&minecraft_version_cache_dir)?;
        fs::create_dir_all(&minecraft_assets_dir)?;
        fs::create_dir_all(&minecraft_libraries_dir)?;
    }
    cancellation_token.bail_if_cancelled()?;
    let (existing_lockfile, lockfile, repositories, dependencies, jdk_pins) =
        if let Some(project) = target.named_project() {
            target.recheck()?;
            let inputs = project.dependencies();
            let legacy = inputs.original_lock().clone().into_latest();
            let repositories = legacy.repositories.clone();
            let dependencies = prepared_parsed_dependencies(inputs)?;
            (
                Some(legacy.clone()),
                Some(legacy),
                repositories,
                dependencies,
                None,
            )
        } else {
            let (v3_lockfile, jdk_pins) = {
                let input = fs::read_to_string(&lockfile_path)
                    .wrap_err_with(|| format!("Failed to read {}", lockfile_path.display()))?;
                toolchain_lockfile_schema::read_current_with_jdk_pins(&input)
                    .wrap_err_with(|| format!("Failed to load {}", lockfile_path.display()))?
            };
            let existing_lockfile = {
                let _span = tracing::debug_span!(
                    "plan_project_v3_artifact_lockfile",
                    refresh = options.refresh
                )
                .entered();
                Some(project_v3_artifact_lockfile(
                    &v3_lockfile,
                    minecraft_version,
                    &maven_cache_dir,
                )?)
            };
            let lockfile = if options.refresh {
                None
            } else {
                existing_lockfile.clone()
            };

            let repositories = {
                let _span = tracing::debug_span!("plan_load_repositories").entered();
                v3_lockfile
                    .repositories
                    .iter()
                    .map(|repository| Repository {
                        name: repository.id.clone(),
                        url: repository.url.clone(),
                    })
                    .collect::<Vec<_>>()
            };

            let dependencies = project_v3_dependencies(&v3_lockfile)?;
            (
                existing_lockfile,
                lockfile,
                repositories,
                dependencies,
                jdk_pins,
            )
        };
    let resolver = {
        let _span = tracing::debug_span!(
            "plan_create_resolver",
            repository_count = repositories.len(),
            has_lockfile = lockfile.is_some(),
            has_materialization_lockfile = existing_lockfile.is_some(),
            artifact_source_count = options.artifact_sources.len(),
        )
        .entered();
        if let Some(project) = target.named_project() {
            target.recheck()?;
            Resolver::new_prepared(
                maven_cache_dir.clone(),
                Arc::clone(project.dependencies()),
                false,
                cancellation_token.clone(),
            )?
            .existing_only(target.retained_inputs().is_some())
        } else {
            let resolver = Resolver::new(
                maven_cache_dir.clone(),
                repositories.clone(),
                options.refresh,
                options.allow_local_artifact_cache,
                options.artifact_sources.clone(),
                lockfile.clone(),
                existing_lockfile.clone(),
                cancellation_token.clone(),
            )?;
            if target.development_target().is_some() {
                resolver.require_immutable_catalog()?
            } else {
                resolver
            }
        }
    }
    .with_cache_owner(options.derived_cache_root.clone())
    .with_build_environment(&options.host, &options.java_trust);
    cancellation_token.bail_if_cancelled()?;

    let loader_toolchain = {
        let _span = tracing::debug_span!(
            "plan_resolve_loader_toolchain",
            dependency_count = dependencies.len(),
        )
        .entered();
        if let Some(project) = target.named_project() {
            if project.receipt().released_inputs.loader_kind == "neogradle_userdev" {
                validate_named_neoform_compile(project)?;
                loader_toolchain_plan(
                    LoaderToolchainKind::NeoGradleUserdev,
                    &MavenCoordinate::parse(&project.receipt().released_inputs.loader_coordinate)?,
                )
            } else {
                let recipe = named_forge_compile_recipe_for_project(project)?;
                loader_toolchain_plan(
                    named_forge_loader_kind(recipe),
                    &MavenCoordinate::parse(recipe.loader_coordinate)?,
                )
            }
        } else {
            resolve_loader_toolchain(&dependencies, minecraft_version, loader_version)?
        }
    };
    cancellation_token.bail_if_cancelled()?;
    let (java_release, java) = {
        let _span = tracing::debug_span!(
            "plan_resolve_java",
            has_java_home = options.java_home.is_some(),
        )
        .entered();
        let java_release = if let Some(project) = target.named_project() {
            u32::from(project.receipt().compiler_release)
        } else {
            read_java_toolchain_release(&minecraft_dir, minecraft_version)?
        };
        let required_java = if let Some(project) = target.named_project() {
            u32::from(project.receipt().tool_jvm_minimum)
        } else {
            required_java_runtime_major(&loader_toolchain, java_release)
        };
        target.recheck()?;

        let java = {
            let jdk_resolution = if target.is_catalog_owned() {
                refuse_named_sdk_jvm_overrides(|name| options.host.value(name))?;
                let discovered = if options.java_home.is_none() {
                    jdk::resolve_java_for_lockfile(
                        &options.host,
                        None,
                        jdk_pins.as_deref(),
                        required_java,
                        &common_cache_dir.join("jbrsdk"),
                        false,
                    )?
                    .home
                } else {
                    None
                };
                let home = options
                    .java_home
                    .as_deref()
                    .or(discovered.as_deref())
                    .ok_or_else(|| {
                        eyre::eyre!("named compile requires an explicit checked SDK home")
                    })?;
                resolve_checked_java_home(
                    &options.host,
                    home,
                    jdk_pins.as_deref(),
                    required_java,
                    &common_cache_dir,
                    cancellation_token,
                )?
            } else {
                jdk::resolve_java_for_lockfile(
                    &options.host,
                    options.java_home.as_deref(),
                    jdk_pins.as_deref(),
                    required_java,
                    &common_cache_dir.join("jbrsdk"),
                    false,
                )?
            };
            java_plan_from_resolution(jdk_resolution, options.pinned_sdk.as_deref())?
        };
        (java_release, java)
    };
    let mut java = java;
    java.java_trust_sha256 = options
        .java_trust
        .for_major(java.major_version)?
        .as_deref()
        .map(super::java_trust::JavaTrust::identity);
    if target.is_catalog_owned() {
        target.recheck()?;
        let sdk_identity = named_sdk_identity(&java)?;
        cache_dir = prepare_named_project_cache(
            target,
            &java,
            &sdk_identity,
            &loader_toolchain,
            minecraft_version,
            options,
            cancellation_token,
        )?;
        java.execution_identity = Some(sdk_identity);
        state_dir = cache_dir.join("state");
        for directory in [
            &state_dir,
            &maven_cache_dir,
            &minecraft_version_cache_dir,
            &minecraft_assets_dir,
            &minecraft_libraries_dir,
        ] {
            fs::create_dir_all(directory)?;
        }
    }
    target.recheck()?;

    let (forge_userdev, mcp_config) = {
        let _span =
            tracing::debug_span!("plan_resolve_loader_artifacts", loader_kind = ?loader_toolchain.kind)
                .entered();
        let forge_userdev_coordinate =
            MavenCoordinate::parse(&loader_toolchain.userdev_coordinate)?;
        let forge_userdev_artifact = resolver.resolve_artifact(
            ArtifactId::from("forge-userdev"),
            &forge_userdev_coordinate,
            ArtifactPurpose::from("Loader userdev configuration and patches"),
        )?;
        cancellation_token.bail_if_cancelled()?;
        let forge_userdev = read_forge_userdev(&forge_userdev_artifact)?;

        let mcp_config = if loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
            None
        } else if let Some(mcp) = &forge_userdev.mcp {
            let mcp_coordinate = MavenCoordinate::parse(mcp)?;
            let mcp_artifact = resolver.resolve_artifact(
                ArtifactId::from("mcp-config"),
                &mcp_coordinate,
                ArtifactPurpose::from("MCPConfig clean-slate Minecraft pipeline"),
            )?;
            cancellation_token.bail_if_cancelled()?;
            Some(read_mcp_config(&mcp_artifact)?)
        } else {
            None
        };
        (forge_userdev, mcp_config)
    };

    let mut artifacts = Vec::new();
    artifacts.push(forge_userdev.artifact.clone());
    if let Some(mcp_config) = &mcp_config {
        artifacts.push(mcp_config.artifact.clone());
    }

    let core_coordinates = {
        let _span = tracing::debug_span!(
            "plan_select_core_artifacts",
            loader_kind = ?loader_toolchain.kind,
            mapping_channel = mapping_channel.as_str(),
        )
        .entered();
        core_coordinates(
            &loader_toolchain,
            &mapping_channel,
            &mapping_version,
            &forge_userdev,
            mcp_config.as_ref(),
            &dependencies,
            target.named_project(),
        )?
    };
    {
        let _span = tracing::debug_span!(
            "plan_resolve_core_artifacts",
            artifact_count = core_coordinates.len(),
        )
        .entered();
        artifacts.extend(resolver.resolve_artifacts(core_coordinates)?);
    };

    let minecraft = {
        let _span = tracing::debug_span!("plan_resolve_minecraft_inputs").entered();
        if target.named_project().is_some() {
            resolve_frozen_minecraft_plan(
                options.derived_cache_root.as_deref(),
                target,
                &minecraft_cache_dir,
                &resolver.client,
                cancellation_token,
            )?
        } else if let BuildProjectIdentity::Development { project, target } = target
            && loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev
        {
            resolve_development_minecraft_plan(
                options.derived_cache_root.as_deref(),
                project,
                &target.receipt.dependency_profile,
                &minecraft_cache_dir,
                &resolver.client,
                cancellation_token,
            )?
        } else {
            resolve_minecraft_plan(
                options.derived_cache_root.as_deref(),
                &minecraft_cache_dir,
                &resolver.client,
                minecraft_version,
                cancellation_token,
            )?
        }
    };
    if let Some(manifest) = &minecraft.version_manifest {
        artifacts.push(manifest.clone());
    }
    artifacts.push(minecraft.version_json.clone());
    cancellation_token.bail_if_cancelled()?;

    let dependency_plans = {
        let _span = tracing::debug_span!(
            "plan_resolve_project_dependencies",
            parsed_dependency_count = dependencies.len(),
            loader_kind = ?loader_toolchain.kind,
        )
        .entered();
        let selected = dependencies
            .iter()
            .filter(|dependency| should_plan_project_dependency(&loader_toolchain, dependency))
            .collect::<Vec<_>>();
        let mut dependency_plans =
            resolver.resolve_dependencies(selected.iter().map(|dependency| {
                (
                    dependency.configuration.clone(),
                    dependency.coordinate.clone(),
                )
            }))?;
        for (plan, dependency) in dependency_plans.iter_mut().zip(selected) {
            plan.bundle.clone_from(&dependency.bundle);
            plan.artifact_treatment = dependency.artifact_treatment;
            plan.data_run_policy = dependency.data_run_policy;
        }
        if loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
            let _span = tracing::debug_span!(
                "plan_resolve_transitive_runtime_dependencies",
                root_dependency_count = dependency_plans.len(),
            )
            .entered();
            add_transitive_runtime_dependency_plans(&resolver, dependency_plans)?
        } else {
            dependency_plans
        }
    };
    cancellation_token.bail_if_cancelled()?;

    let graph = {
        let _span = tracing::debug_span!(
            "plan_build_graph",
            dependency_count = dependency_plans.len(),
        )
        .entered();
        build_graph(
            minecraft_version,
            &rust_output_jar,
            &dependency_plans,
            &loader_toolchain,
        )
    };

    let mut plan = {
        let _span = tracing::debug_span!(
            "plan_assemble",
            artifact_count = artifacts.len(),
            dependency_count = dependency_plans.len(),
            graph_node_count = graph.len(),
        )
        .entered();
        BuildPlan {
            host: options.host.clone(),
            java_trust: options.java_trust.clone(),
            schema_version: if target.is_catalog_owned() { 2 } else { 1 },
            mode: match options.mode {
                BuildMode::Plan => "plan".to_string(),
                BuildMode::Build => "build".to_string(),
            },
            branch_name: target.legacy_branch().cloned(),
            minecraft_version: MinecraftVersion::parse(minecraft_version)?,
            worktree_path: target.legacy_branch().map(|_| worktree_path),
            minecraft_dir,
            gradle_output_jar,
            rust_output_jar,
            output_name: options.output_name.clone(),
            reuse_named_candidate: options.reuse_named_candidate,
            cache_dir,
            common_cache_dir,
            state_dir,
            maven_cache_dir,
            minecraft_cache_dir,
            minecraft_version_cache_dir,
            minecraft_assets_dir,
            minecraft_libraries_dir,
            lockfile_path,
            lockfile,
            java,
            java_release,
            refresh: options.refresh,
            rebuild_shared_mcp: false,
            allow_local_artifact_cache: options.allow_local_artifact_cache,
            artifact_sources: options.artifact_sources.clone(),
            properties,
            repositories,
            loader_toolchain,
            artifacts,
            minecraft,
            forge_userdev: Some(forge_userdev),
            mcp_config,
            dependencies: dependency_plans,
            graph,
            artifact_portability: ArtifactPortabilityAudit::default(),
            warnings,
            catalog_project: target
                .named_project()
                .map(|project| project.receipt().clone()),
            identity: target.clone(),
            cache_owner: options.derived_cache_root.clone(),
            derived_cache_root: options
                .derived_cache_root
                .as_ref()
                .map(|root| root.path().to_path_buf()),
            pinned_sdk: options.pinned_sdk.clone(),
        }
    };
    {
        let _span = tracing::debug_span!(
            "plan_audit_artifact_portability",
            artifact_count = plan.artifacts.len(),
            dependency_count = plan.dependencies.len(),
        )
        .entered();
        plan.artifact_portability = artifact_portability_audit(&plan)?;
    };
    cancellation_token.bail_if_cancelled()?;
    {
        let _span = tracing::debug_span!(
            "plan_finalize",
            require_portable_artifacts = options.require_portable_artifacts,
            fresh_slate_portable = plan.artifact_portability.fresh_slate_portable,
        )
        .entered();
        if !plan.artifact_portability.fresh_slate_portable {
            plan.warnings.push(format!(
                "Artifact portability audit found {} non-portable artifact(s); use --require-portable-artifacts to make this a hard failure.",
                plan.artifact_portability.non_portable_artifacts
            ));
        }
        if options.require_portable_artifacts {
            enforce_portable_artifacts(&plan)?;
        }
    }
    Ok(plan)
}

#[expect(
    clippy::too_many_lines,
    reason = "Artifact portability audit is a linear report builder; splitting it would obscure the ordering."
)]
fn artifact_portability_audit(plan: &BuildPlan) -> eyre::Result<ArtifactPortabilityAudit> {
    let mut inputs = BTreeMap::<(Option<String>, PathBuf), ArtifactPortabilityInput>::new();
    for artifact in &plan.artifacts {
        push_artifact_portability_input(
            plan,
            &mut inputs,
            ArtifactPortabilityInput {
                coordinate: artifact
                    .provenance
                    .coordinate
                    .clone()
                    .or_else(|| artifact.coordinate.clone()),
                source: artifact.provenance.source.clone(),
                cache_path: artifact.cache_path.clone(),
                original_path: artifact.provenance.original_path.clone(),
                source_relative_path: artifact.provenance.source_relative_path.clone(),
                source_git: artifact.provenance.source_git.clone(),
                source_build: artifact.provenance.source_build.clone(),
            },
        );
    }
    let dependency_provenance = {
        let _span = tracing::debug_span!(
            "artifact_portability_dependency_inputs",
            dependencies = plan.dependencies.len()
        )
        .entered();
        plan.dependencies
            .par_iter()
            .map(|dependency| {
                let _span = tracing::debug_span!(
                    "artifact_portability_dependency_input",
                    coordinate = %dependency.resolved_notation,
                    cache_path = %dependency.cache_path.display()
                )
                .entered();
                let actual_hash =
                    ContentHash::from_path(&dependency.cache_path, ContentHashAlgorithm::Blake3)?;
                let provenance =
                    read_artifact_provenance(&dependency.cache_path)?.unwrap_or_else(|| {
                        artifact_provenance(
                            ArtifactSource::ExistingSfmCacheUnknown,
                            Some(dependency.resolved_notation.clone()),
                            None,
                            None,
                            None,
                            None,
                            actual_hash,
                        )
                    });

                eyre::Ok((dependency, provenance))
            })
            .collect::<Vec<eyre::Result<_>>>()
            .into_iter()
            .collect::<eyre::Result<Vec<_>>>()?
    };

    for (dependency, provenance) in dependency_provenance {
        push_artifact_portability_input(
            plan,
            &mut inputs,
            ArtifactPortabilityInput {
                coordinate: provenance
                    .coordinate
                    .clone()
                    .or_else(|| Some(dependency.resolved_notation.clone())),
                source: provenance.source,
                cache_path: dependency.cache_path.clone(),
                original_path: provenance.original_path,
                source_relative_path: provenance.source_relative_path,
                source_git: provenance.source_git,
                source_build: provenance.source_build,
            },
        );
    }

    let total_artifacts = inputs.len();
    let mut portable_artifacts = 0usize;
    let mut explicit_source_artifacts = 0usize;
    let mut local_cache_artifacts = 0usize;
    let mut unknown_cache_artifacts = 0usize;
    let mut issues = Vec::new();

    for input in inputs.into_values() {
        if input.source.is_fresh_slate_portable() {
            portable_artifacts += 1;
            continue;
        }

        match input.source {
            ArtifactSource::ExplicitSource => explicit_source_artifacts += 1,
            ArtifactSource::ExistingSfmCacheUnknown => unknown_cache_artifacts += 1,
            ArtifactSource::SourceBuild => {}
            ref source if source.is_local_cache() => local_cache_artifacts += 1,
            _ => {}
        }
        issues.push(ArtifactPortabilityIssue {
            coordinate: input.coordinate,
            source: input.source.clone(),
            cache_path: portable_cache_path(plan, &input.cache_path),
            original_path: input.original_path,
            source_relative_path: input.source_relative_path,
            source_git: input.source_git,
            source_build: input.source_build,
            reason: artifact_portability_reason(&input.source).to_string(),
            remediation: artifact_portability_remediation(&input.source).to_string(),
        });
    }

    let non_portable_artifacts = issues.len();
    Ok(ArtifactPortabilityAudit {
        fresh_slate_portable: non_portable_artifacts == 0,
        total_artifacts,
        portable_artifacts,
        non_portable_artifacts,
        explicit_source_artifacts,
        local_cache_artifacts,
        unknown_cache_artifacts,
        issues,
    })
}

fn push_artifact_portability_input(
    plan: &BuildPlan,
    inputs: &mut BTreeMap<(Option<String>, PathBuf), ArtifactPortabilityInput>,
    input: ArtifactPortabilityInput,
) {
    let key = (
        input.coordinate.clone(),
        portable_cache_path(plan, &input.cache_path),
    );
    inputs.entry(key).or_insert(input);
}

fn artifact_portability_reason(source: &ArtifactSource) -> &'static str {
    match source {
        ArtifactSource::ExplicitSource => {
            "artifact was imported from an explicit local artifact source"
        }
        ArtifactSource::SourceBuild => {
            "artifact can be recreated from recorded source build provenance"
        }
        ArtifactSource::LocalM2Cache => "artifact was bootstrapped from the local Maven cache",
        ArtifactSource::LocalGradleModuleCache => {
            "artifact was bootstrapped from the local Gradle module cache"
        }
        ArtifactSource::ExistingSfmCacheUnknown => {
            "artifact exists in the SFM cache without a provenance sidecar"
        }
        ArtifactSource::RemoteMaven | ArtifactSource::RemoteHttp => {
            "artifact can be resolved from configured remote provenance"
        }
    }
}

fn artifact_portability_remediation(source: &ArtifactSource) -> &'static str {
    match source {
        ArtifactSource::ExplicitSource => {
            "publish or host the artifact in a configured repository, provide the same source with --artifact-source, or add a reproducible source-build/import step"
        }
        ArtifactSource::LocalM2Cache | ArtifactSource::LocalGradleModuleCache => {
            "resolve the artifact from a configured remote repository or re-import it from an explicit source so the lockfile does not depend on Maven-created local caches"
        }
        ArtifactSource::ExistingSfmCacheUnknown => {
            "refresh the artifact from remote Maven/HTTP or import it from an explicit source so SFM records provenance"
        }
        ArtifactSource::SourceBuild | ArtifactSource::RemoteMaven | ArtifactSource::RemoteHttp => {
            "no remediation required"
        }
    }
}

fn enforce_portable_artifacts(plan: &BuildPlan) -> eyre::Result<()> {
    if plan.artifact_portability.fresh_slate_portable {
        return Ok(());
    }

    let mut message = format!(
        "Artifact portability audit failed for {}: {} non-portable artifact(s)",
        plan.target_label(),
        plan.artifact_portability.non_portable_artifacts
    );
    for issue in plan.artifact_portability.issues.iter().take(10) {
        let coordinate = issue.coordinate.as_deref().unwrap_or("<unknown>");
        write!(
            message,
            "\n- {coordinate} [{}] at {}: {}",
            issue.source.label(),
            issue.cache_path.display(),
            issue.remediation
        )?;
    }
    if plan.artifact_portability.issues.len() > 10 {
        write!(
            message,
            "\n- ... and {} more",
            plan.artifact_portability.issues.len() - 10
        )?;
    }
    eyre::bail!(message)
}

fn core_coordinates(
    loader_toolchain: &LoaderToolchainPlan,
    mapping_channel: &str,
    mapping_version: &str,
    userdev: &ForgeUserdevPlan,
    mcp_config: Option<&McpConfigPlan>,
    dependencies: &[ParsedDependency],
    named_project: Option<&source_projection::frozen_recipe_project::FrozenRecipeProject>,
) -> eyre::Result<Vec<(ArtifactId, MavenCoordinate, ArtifactPurpose)>> {
    let mut coordinates = Vec::new();

    if let Some(sources) = userdev
        .sources
        .as_deref()
        .or(loader_toolchain.sources_coordinate.as_deref())
    {
        let artifact_id = if loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
            "neoforge-sources"
        } else {
            "forge-sources"
        };
        coordinates.push((
            ArtifactId::from(artifact_id),
            MavenCoordinate::parse(sources)?,
            ArtifactPurpose::from("Loader source patch application"),
        ));
    }

    if let Some(universal) = userdev
        .universal
        .as_deref()
        .or(loader_toolchain.universal_coordinate.as_deref())
    {
        let artifact_id = if loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
            "neoforge-universal"
        } else {
            "forge-universal"
        };
        coordinates.push((
            ArtifactId::from(artifact_id),
            MavenCoordinate::parse(universal)?,
            ArtifactPurpose::from("Loader userdev resource merge"),
        ));
    }

    let neoform_coordinate = userdev.neo_form.as_ref().or_else(|| {
        (loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev)
            .then_some(userdev.mcp.as_ref())
            .flatten()
    });
    if let Some(neo_form) = neoform_coordinate {
        coordinates.push((
            ArtifactId::from("neoform-config"),
            MavenCoordinate::parse(neo_form)?,
            ArtifactPurpose::from("NeoForm clean-slate Minecraft pipeline"),
        ));
    }

    if mapping_channel == "parchment" {
        coordinates.push((
            ArtifactId::from("parchment-data"),
            parchment_coordinate(mapping_version)?,
            ArtifactPurpose::from("Parchment names layered over official mappings"),
        ));
    }

    add_userdev_library_coordinates(&mut coordinates, userdev)?;

    if loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        coordinates.push((
            ArtifactId::from("tool-neoform-runtime"),
            MavenCoordinate::parse(NEOFORM_RUNTIME_COORDINATE)?,
            ArtifactPurpose::from("NeoForm Runtime userdev execution"),
        ));
        add_userdev_test_library_coordinates(&mut coordinates, userdev)?;
        add_project_tool_coordinates(&mut coordinates, dependencies)?;
        return Ok(coordinates);
    }

    if let Some(binpatcher) = &userdev.binpatcher {
        coordinates.push((
            ArtifactId::from("forge-binarypatcher"),
            MavenCoordinate::parse(binpatcher)?,
            ArtifactPurpose::from("Forge binary patch application"),
        ));
    }

    if let Some(project) = named_project {
        add_named_forge_mcp_tool_coordinates(&mut coordinates, project, mcp_config)?;
    } else {
        add_mcp_tool_coordinates(&mut coordinates, mcp_config)?;
    }

    add_project_tool_coordinates(&mut coordinates, dependencies)?;

    Ok(coordinates)
}

fn add_userdev_library_coordinates(
    coordinates: &mut Vec<(ArtifactId, MavenCoordinate, ArtifactPurpose)>,
    userdev: &ForgeUserdevPlan,
) -> eyre::Result<()> {
    let mut userdev_coordinates = userdev
        .libraries
        .iter()
        .chain(userdev.modules.iter())
        .cloned()
        .collect::<Vec<_>>();
    userdev_coordinates.sort();
    userdev_coordinates.dedup();

    for (index, coordinate) in userdev_coordinates.iter().enumerate() {
        coordinates.push((
            ArtifactId::from(format!("forge-userdev-library-{index}")),
            MavenCoordinate::parse(coordinate)?,
            ArtifactPurpose::from("Forge userdev compile classpath"),
        ));
    }
    Ok(())
}

fn add_userdev_test_library_coordinates(
    coordinates: &mut Vec<(ArtifactId, MavenCoordinate, ArtifactPurpose)>,
    userdev: &ForgeUserdevPlan,
) -> eyre::Result<()> {
    for (index, coordinate) in userdev.test_libraries.iter().enumerate() {
        coordinates.push((
            ArtifactId::from(format!("forge-userdev-test-library-{index}")),
            MavenCoordinate::parse(coordinate)?,
            ArtifactPurpose::from("Forge userdev game-test runtime classpath"),
        ));
    }
    Ok(())
}

fn should_plan_project_dependency(
    loader_toolchain: &LoaderToolchainPlan,
    dependency: &ParsedDependency,
) -> bool {
    if dependency.coordinate.to_string() == loader_toolchain.base_coordinate {
        return false;
    }

    if !is_planned_project_dependency_configuration(&dependency.configuration) {
        return false;
    }

    true
}

fn is_planned_project_dependency_configuration(configuration: &str) -> bool {
    matches!(
        configuration,
        "implementation"
            | "compileOnly"
            | "runtimeOnly"
            | "jarJar"
            | "annotationProcessor"
            | "gametestImplementation"
            | "gametestCompileOnly"
            | "gametestRuntimeOnly"
    )
}

fn add_transitive_runtime_dependency_plans(
    resolver: &Resolver,
    mut dependencies: Vec<DependencyPlan>,
) -> eyre::Result<Vec<DependencyPlan>> {
    let selected_roots = dependencies
        .iter()
        .filter(|dependency| is_runtime_transitive_root(&dependency.configuration))
        .map(|dependency| {
            (
                dependency.configuration.clone(),
                dependency.resolved_notation.clone(),
            )
        })
        .collect::<Vec<_>>();
    if let Some(rows) = resolver.frozen_runtime_rows_for_selected_roots(&selected_roots)? {
        // Schema 2 records an ordered global closure, not per-root POM edges.
        // Keep every recorded role and let the strict resolver retain its policy.
        for row in rows {
            dependencies.push(resolver.resolve_dependency(
                &row.configuration,
                &MavenCoordinate::parse(&row.requested_coordinate)?,
            )?);
        }
        return Ok(dependencies);
    }
    let mut seen = dependencies
        .iter()
        .map(|dependency| dependency.resolved_notation.clone())
        .collect::<BTreeSet<_>>();
    let mut queue = dependencies
        .iter()
        // Loader-managed mods retain their declared artifact and loader metadata.
        // Only plain libraries use per-root Maven closure discovery. The strict
        // frozen global runtime closure above keeps its original root sequence.
        .filter(|dependency| {
            is_runtime_transitive_root(&dependency.configuration)
                && dependency.artifact_treatment
                    != toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::LoaderManagedMod
        })
        .filter_map(|dependency| MavenCoordinate::parse(&dependency.resolved_notation).ok())
        .collect::<Vec<_>>();

    while let Some(root) = queue.pop() {
        resolver.cancellation_token.bail_if_cancelled()?;
        for coordinate in resolver.resolve_pom_runtime_dependencies(&root)? {
            let key = coordinate.to_string();
            if !seen.insert(key) {
                continue;
            }
            let dependency = resolver.resolve_dependency("transitiveRuntime", &coordinate)?;
            queue.push(MavenCoordinate::parse(&dependency.resolved_notation)?);
            dependencies.push(dependency);
        }
    }

    Ok(dependencies)
}

fn is_runtime_transitive_root(configuration: &str) -> bool {
    matches!(
        configuration,
        "implementation" | "runtimeOnly" | "gametestImplementation" | "gametestRuntimeOnly"
    )
}

fn add_project_tool_coordinates(
    coordinates: &mut Vec<(ArtifactId, MavenCoordinate, ArtifactPurpose)>,
    dependencies: &[ParsedDependency],
) -> eyre::Result<()> {
    add_project_compile_annotation_coordinates(coordinates)?;
    for dependency in dependencies {
        if dependency.configuration == "annotationProcessor" {
            coordinates.push((
                ArtifactId::from("mixin-annotation-processor"),
                dependency.coordinate.clone(),
                ArtifactPurpose::from("Mixin refmap generation"),
            ));
        }
    }
    for (index, coordinate) in antlr_classpath_coordinates(antlr_tool_version(dependencies))?
        .into_iter()
        .enumerate()
    {
        let artifact_id = if index == 0 {
            "antlr-tool".to_string()
        } else {
            format!("antlr-tool-dependency-{index}")
        };
        coordinates.push((
            ArtifactId::from(artifact_id),
            MavenCoordinate::parse(&coordinate)?,
            ArtifactPurpose::from("ANTLR grammar generation"),
        ));
    }
    Ok(())
}

fn antlr_tool_version(dependencies: &[ParsedDependency]) -> &str {
    dependencies
        .iter()
        .find(|dependency| dependency.configuration == "antlr")
        .map_or("4.9.1", |dependency| dependency.coordinate.version.as_str())
}

fn add_project_compile_annotation_coordinates(
    coordinates: &mut Vec<(ArtifactId, MavenCoordinate, ArtifactPurpose)>,
) -> eyre::Result<()> {
    for (artifact_id, coordinate) in PROJECT_COMPILE_ANNOTATION_COORDINATES {
        coordinates.push((
            ArtifactId::from(artifact_id),
            MavenCoordinate::parse(coordinate)?,
            ArtifactPurpose::from("Project compile annotations"),
        ));
    }
    Ok(())
}

fn add_mcp_tool_coordinates(
    coordinates: &mut Vec<(ArtifactId, MavenCoordinate, ArtifactPurpose)>,
    mcp_config: Option<&McpConfigPlan>,
) -> eyre::Result<()> {
    for (id, function_name, fallback_coordinate, required_for) in [
        (
            "tool-installer-tools-1-2",
            "mergeMappings",
            "net.minecraftforge:installertools:1.2.0:fatjar",
            "MCPConfig MERGE_MAPPING function",
        ),
        (
            "tool-installer-tools-1-3",
            "bundleExtractJar",
            "net.minecraftforge:installertools:1.3.0:fatjar",
            "MCPConfig server bundle extraction",
        ),
        (
            "tool-forgeflower",
            "decompile",
            "net.minecraftforge:forgeflower:1.5.605.9",
            "MCPConfig decompile function",
        ),
        (
            "tool-mergetool-1-1-5",
            "merge",
            "net.minecraftforge:mergetool:1.1.5:fatjar",
            "MCPConfig client/server merge function",
        ),
        (
            "tool-fart",
            "rename",
            "net.minecraftforge:ForgeAutoRenamingTool:0.1.22:all",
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
    ] {
        coordinates.push((
            ArtifactId::from(id),
            MavenCoordinate::parse(&mcp_function_coordinate(
                mcp_config,
                function_name,
                fallback_coordinate,
            ))?,
            ArtifactPurpose::from(required_for),
        ));
    }

    Ok(())
}

fn mcp_function_coordinate(
    mcp_config: Option<&McpConfigPlan>,
    function_name: &str,
    fallback_coordinate: &str,
) -> String {
    mcp_config
        .and_then(|config| config.function_coordinates.get(function_name))
        .cloned()
        .unwrap_or_else(|| fallback_coordinate.to_string())
}

fn parchment_coordinate(mapping_version: &str) -> eyre::Result<MavenCoordinate> {
    let parts = mapping_version.split('-').collect::<Vec<_>>();
    let (mc_version, date) = match parts.as_slice() {
        [date, mc_version] if looks_like_parchment_date(date) => (*mc_version, *date),
        [mc_version, date] if looks_like_parchment_date(date) => (*mc_version, *date),
        [mc_version, date, _target_version] if looks_like_parchment_date(date) => {
            (*mc_version, *date)
        }
        _ => {
            eyre::bail!("Unsupported parchment mapping_version: {mapping_version}");
        }
    };
    MavenCoordinate::parse(&format!(
        "org.parchmentmc.data:parchment-{mc_version}:{date}@zip"
    ))
}

fn looks_like_parchment_date(value: &str) -> bool {
    let mut parts = value.split('.');
    let Some(year) = parts.next() else {
        return false;
    };
    year.len() == 4
        && year.chars().all(|character| character.is_ascii_digit())
        && parts.all(|part| {
            !part.is_empty() && part.chars().all(|character| character.is_ascii_digit())
        })
}

fn resolve_mapping_settings(
    properties: &BTreeMap<String, String>,
    minecraft_version: &str,
) -> (String, String) {
    if let (Some(channel), Some(version)) = (
        properties.get("mapping_channel"),
        properties.get("mapping_version"),
    ) {
        return (channel.clone(), version.clone());
    }

    if let (Some(parchment_minecraft), Some(parchment_version)) = (
        properties.get("neogradle.subsystems.parchment.minecraftVersion"),
        properties.get("neogradle.subsystems.parchment.mappingsVersion"),
    ) {
        return (
            "parchment".to_string(),
            format!("{parchment_version}-{parchment_minecraft}"),
        );
    }

    ("official".to_string(), minecraft_version.to_string())
}

fn resolve_loader_toolchain(
    dependencies: &[ParsedDependency],
    minecraft_version: &str,
    loader_version: &str,
) -> eyre::Result<LoaderToolchainPlan> {
    if let Some(dependency) = dependencies
        .iter()
        .find(|dependency| dependency.configuration == "minecraft")
    {
        let coordinate = dependency.coordinate.clone();
        let kind = if coordinate.group == "net.minecraftforge" && coordinate.artifact == "forge" {
            LoaderToolchainKind::ForgeGradleForge
        } else if coordinate.group == "net.neoforged" && coordinate.artifact == "forge" {
            LoaderToolchainKind::ForgeGradleNeoForgeGroup
        } else if coordinate.group == "net.neoforged" && coordinate.artifact == "neoforge" {
            LoaderToolchainKind::NeoGradleUserdev
        } else {
            eyre::bail!(
                "Unsupported ForgeGradle minecraft dependency: {}",
                coordinate
            );
        };

        return Ok(loader_toolchain_plan(kind, &coordinate));
    }

    if let Some(dependency) = dependencies.iter().find(|dependency| {
        dependency.coordinate.group == "net.neoforged"
            && dependency.coordinate.artifact == "neoforge"
    }) {
        return Ok(loader_toolchain_plan(
            LoaderToolchainKind::NeoGradleUserdev,
            &dependency.coordinate,
        ));
    }

    let fallback = MavenCoordinate::parse(&format!(
        "net.minecraftforge:forge:{minecraft_version}-{loader_version}"
    ))?;
    Ok(loader_toolchain_plan(
        LoaderToolchainKind::ForgeGradleForge,
        &fallback,
    ))
}

fn loader_toolchain_plan(
    kind: LoaderToolchainKind,
    base_coordinate: &MavenCoordinate,
) -> LoaderToolchainPlan {
    let userdev_coordinate = base_coordinate.with_classifier("userdev");
    let sources_coordinate = base_coordinate.with_classifier("sources");
    let universal_coordinate = base_coordinate.with_classifier("universal");

    LoaderToolchainPlan {
        kind,
        base_coordinate: base_coordinate.to_string(),
        userdev_coordinate: userdev_coordinate.to_string(),
        sources_coordinate: Some(sources_coordinate.to_string()),
        universal_coordinate: Some(universal_coordinate.to_string()),
    }
}

fn resolve_minecraft_plan(
    cache_owner: Option<&native_cache_root::NativeCacheRoot>,
    minecraft_cache: &Path,
    client: &Client,
    minecraft_version: &str,
    cancellation_token: &CancellationToken,
) -> eyre::Result<MinecraftPlan> {
    cancellation_token.bail_if_cancelled()?;
    fs::create_dir_all(minecraft_cache)?;
    let metadata_cache = minecraft_cache.join("metadata");
    fs::create_dir_all(&metadata_cache)?;
    let manifest_path = metadata_cache.join("version_manifest_v2.json");
    download_to_path(
        cache_owner,
        cancellation_token,
        client,
        VERSION_MANIFEST_URL,
        &manifest_path,
    )?;
    cancellation_token.bail_if_cancelled()?;
    let manifest: MojangVersionManifest = read_json_file(&manifest_path)?;
    let version_url = manifest
        .versions
        .iter()
        .find_map(|version| (version.id == minecraft_version).then_some(version.url.as_str()))
        .ok_or_else(|| {
            eyre::eyre!("Minecraft version {minecraft_version} not found in Mojang manifest")
        })?;

    let version_cache = minecraft_cache.join("versions").join(minecraft_version);
    fs::create_dir_all(&version_cache)?;
    let version_json_path = version_cache.join("version.json");
    download_to_path(
        cache_owner,
        cancellation_token,
        client,
        version_url,
        &version_json_path,
    )?;
    cancellation_token.bail_if_cancelled()?;
    let version_json: MinecraftVersionJson = read_json_file(&version_json_path)?;
    let libraries_count = version_json.libraries.len();

    Ok(MinecraftPlan {
        version_manifest: Some(plain_artifact(
            ArtifactId::from("minecraft-version-manifest"),
            VERSION_MANIFEST_URL,
            manifest_path,
            ArtifactPurpose::from("Minecraft version discovery"),
        )?),
        version_json: plain_artifact(
            ArtifactId::from("minecraft-version-json"),
            version_url,
            version_json_path,
            ArtifactPurpose::from("Minecraft libraries and downloads"),
        )?,
        client_jar_url: version_json.downloads.client.url,
        server_jar_url: version_json.downloads.server.url,
        client_mappings_url: version_json
            .downloads
            .client_mappings
            .map(|download| download.url),
        server_mappings_url: version_json
            .downloads
            .server_mappings
            .map(|download| download.url),
        libraries_count,
        authenticated_inputs: None,
    })
}

fn read_forge_userdev(artifact: &ArtifactPlan) -> eyre::Result<ForgeUserdevPlan> {
    let config: ForgeUserdevConfig = read_zip_json_entry(&artifact.cache_path, "config.json")?;
    let binpatcher = config
        .binpatcher
        .as_ref()
        .and_then(|binpatcher| binpatcher.version.clone());
    let modules = config.modules;
    let libraries = config.libraries;
    let module_count = modules.len();
    let library_count = libraries.len();
    let test_libraries = config.test_libraries;
    let run_configs = config.runs.keys().cloned().collect();

    Ok(ForgeUserdevPlan {
        artifact: ArtifactPlan {
            id: artifact.id.clone(),
            coordinate: artifact.coordinate.clone(),
            repository: artifact.repository.clone(),
            url: artifact.url.clone(),
            cache_path: artifact.cache_path.clone(),
            sha1: artifact.sha1,
            downloaded: artifact.downloaded,
            required_for: artifact.required_for.clone(),
            provenance: artifact.provenance.clone(),
        },
        spec: config.spec,
        mcp: config.mcp,
        neo_form: config.neo_form,
        sources: config.sources,
        universal: config.universal,
        binpatcher,
        patches: config.patches,
        patches_original_prefix: config.patches_original_prefix,
        patches_modified_prefix: config.patches_modified_prefix,
        access_transformers: config.ats.map_or_else(Vec::new, StringList::into_vec),
        side_strippers: config.sass.map_or_else(Vec::new, StringList::into_vec),
        modules,
        libraries,
        module_count,
        library_count,
        test_libraries,
        run_configs,
    })
}

fn read_mcp_config(artifact: &ArtifactPlan) -> eyre::Result<McpConfigPlan> {
    let config: McpConfigJson = read_zip_json_entry(&artifact.cache_path, "config.json")?;
    let joined_steps = config
        .steps
        .joined
        .iter()
        .filter_map(|step| step.name.as_ref().or(step.step_type.as_ref()).cloned())
        .collect();
    let mut data_keys = Vec::new();
    if config.data.inject.is_some() {
        data_keys.push("inject".to_string());
    }
    if config.data.mappings.is_some() {
        data_keys.push("mappings".to_string());
    }
    if config
        .data
        .patches
        .as_ref()
        .is_some_and(McpPatchData::has_any_patch_root)
    {
        data_keys.push("patches".to_string());
    }
    let function_count = config
        .functions
        .values()
        .filter(|function| function.has_declared_config())
        .count();
    let function_coordinates = config
        .functions
        .iter()
        .filter_map(|(name, function)| {
            function
                .version
                .as_ref()
                .map(|version| (name.clone(), version.clone()))
        })
        .collect();

    Ok(McpConfigPlan {
        artifact: ArtifactPlan {
            id: artifact.id.clone(),
            coordinate: artifact.coordinate.clone(),
            repository: artifact.repository.clone(),
            url: artifact.url.clone(),
            cache_path: artifact.cache_path.clone(),
            sha1: artifact.sha1,
            downloaded: artifact.downloaded,
            required_for: artifact.required_for.clone(),
            provenance: artifact.provenance.clone(),
        },
        joined_steps,
        function_coordinates,
        function_count,
        data_keys,
        library_count: config.libraries.values().map(Vec::len).sum(),
    })
}

#[derive(Clone, Debug)]
struct ParsedDependency {
    configuration: String,
    coordinate: MavenCoordinate,
    bundle: Option<toolchain_lockfile_schema::version::v3::BundlePolicyV3>,
    artifact_treatment: toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3,
    data_run_policy: toolchain_lockfile_schema::version::v3::DataRunPolicyV3,
}

impl ParsedDependency {
    fn loader_managed(&self) -> bool {
        self.artifact_treatment
            == toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::LoaderManagedMod
    }
}

fn project_v3_dependencies(
    lockfile: &toolchain_lockfile_schema::version::v3::ArtifactLockfileV3,
) -> eyre::Result<Vec<ParsedDependency>> {
    let mut projected = Vec::new();
    for dependency in &lockfile.dependencies {
        if dependency.id == lockfile.platform.minecraft_dependency {
            continue;
        }
        for component in &dependency.components {
            let coordinate = component
                .derived_checks
                .resolved_coordinate
                .as_deref()
                .ok_or_else(|| {
                    eyre::eyre!(
                        "Dependency component '{}/{}' has no resolved coordinate.",
                        dependency.id,
                        component.id
                    )
                })?;
            let mut coordinate = MavenCoordinate::parse(coordinate)?;
            let loader_component = dependency.id == lockfile.platform.loader_dependency;
            let configurations = if loader_component {
                vec!["minecraft"]
            } else {
                projected_configurations(&component.declaration.scopes, &coordinate)
            };
            if loader_component {
                coordinate.classifier = None;
            }
            for configuration in configurations {
                projected.push(ParsedDependency {
                    configuration: configuration.to_owned(),
                    coordinate: coordinate.clone(),
                    bundle: (configuration == "jarJar")
                        .then(|| component.declaration.bundle.clone())
                        .flatten(),
                    artifact_treatment: component.declaration.artifact_treatment,
                    data_run_policy: component.declaration.data_run_policy,
                });
            }
        }
    }
    projected.sort_by(|left, right| {
        left.configuration.cmp(&right.configuration).then_with(|| {
            left.coordinate
                .to_string()
                .cmp(&right.coordinate.to_string())
        })
    });
    projected.dedup_by(|left, right| {
        left.configuration == right.configuration
            && left.coordinate == right.coordinate
            && left.bundle == right.bundle
            && left.artifact_treatment == right.artifact_treatment
            && left.data_run_policy == right.data_run_policy
    });
    Ok(projected)
}

fn read_projected_dependencies(lockfile_path: &Path) -> eyre::Result<Vec<ParsedDependency>> {
    let input = fs::read_to_string(lockfile_path)
        .wrap_err_with(|| format!("Failed to read {}", lockfile_path.display()))?;
    let lockfile = toolchain_lockfile_schema::read_current(&input).wrap_err_with(|| {
        format!(
            "Failed to load schema v3 lockfile {}",
            lockfile_path.display()
        )
    })?;
    project_v3_dependencies(&lockfile)
}

/// Native transfer roles from the actual effective development profile.
#[cfg(any(windows, target_os = "linux"))]
pub(super) fn development_nfrt_dependency_rows(
    lock: &toolchain_lockfile_schema::version::v3::ArtifactLockfileV3,
) -> eyre::Result<Vec<source_projection::released_native_inputs::ReleasedPreparedDependency>> {
    use crate::source_projection::released_native_inputs::ReleasedBundlePolicy;
    use crate::source_projection::released_native_inputs::ReleasedPreparedDependency;
    use crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
    use crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3;

    project_v3_dependencies(lock)?
        .into_iter()
        // Loader archives are selected separately by their actual userdev pin.
        .filter(|row| row.configuration != "minecraft")
        .map(|row| {
            let coordinate = row.coordinate.to_string();
            let matches = lock
                .artifacts
                .iter()
                .enumerate()
                .filter(|(_, pin)| pin.coordinate.as_deref() == Some(coordinate.as_str()))
                .collect::<Vec<_>>();
            eyre::ensure!(
                matches.len() == 1,
                "development dependency role requires one exact artifact: {coordinate}"
            );
            let (index, pin) = matches[0];
            Ok(ReleasedPreparedDependency {
                // No schema-2 original row is invented for a schema-4 profile.
                original_dependency_index: None,
                configuration: row.configuration,
                requested_coordinate: coordinate.clone(),
                resolved_coordinate: coordinate,
                artifact_index: index,
                artifact_hash: pin.hash.to_string(),
                artifact_treatment: match row.artifact_treatment {
                    ArtifactTreatmentV3::Plain => "plain",
                    ArtifactTreatmentV3::LoaderManagedMod => "loader_managed_mod",
                }
                .to_owned(),
                data_run_policy: match row.data_run_policy {
                    DataRunPolicyV3::Include => "include",
                    DataRunPolicyV3::Exclude => "exclude",
                }
                .to_owned(),
                bundle: row.bundle.map(|bundle| ReleasedBundlePolicy {
                    accepted_version_range: bundle.accepted_version_range,
                    artifact_version: bundle.artifact_version,
                    is_obfuscated: bundle.is_obfuscated,
                }),
            })
        })
        .collect()
}

fn project_v3_artifact_lockfile(
    lockfile: &toolchain_lockfile_schema::version::v3::ArtifactLockfileV3,
    minecraft_version: &str,
    maven_cache_dir: &Path,
) -> eyre::Result<ArtifactLockfile> {
    use crate::toolchain_lockfile_schema::version::v3::ArtifactProvenanceV3;

    let projected_dependencies = project_v3_dependencies(lockfile)?;
    let loader_artifact_id = lockfile
        .dependencies
        .iter()
        .find(|dependency| dependency.id == lockfile.platform.loader_dependency)
        .and_then(|dependency| dependency.components.first())
        .map(|component| component.derived_checks.artifact_id.as_str());
    let dependencies = projected_dependencies
        .into_iter()
        .map(|dependency| {
            let coordinate = dependency.coordinate.to_string();
            let artifact = lockfile
                .artifacts
                .iter()
                .find(|artifact| {
                    if dependency.configuration == "minecraft" {
                        return loader_artifact_id == Some(artifact.id.as_str());
                    }
                    artifact.coordinate.as_deref() == Some(coordinate.as_str())
                })
                .ok_or_else(|| {
                    eyre::eyre!("Projected dependency artifact is missing: {coordinate}")
                })?;
            Ok(DependencyLockEntry {
                configuration: dependency.configuration,
                notation: coordinate.clone(),
                resolved_notation: coordinate,
                source: if dependency.coordinate.group == "curse.maven" {
                    DependencySource::CurseMaven
                } else {
                    DependencySource::Maven
                },
                dynamic_version: false,
                cache_path: artifact.cache_path.clone(),
            })
        })
        .collect::<eyre::Result<Vec<_>>>()?;
    let artifacts = lockfile
        .artifacts
        .iter()
        .map(|artifact| ArtifactLockEntry {
            coordinate: artifact.coordinate.clone(),
            source: match artifact.provenance {
                ArtifactProvenanceV3::RemoteMaven => ArtifactSource::RemoteMaven,
                ArtifactProvenanceV3::RemoteHttp => ArtifactSource::RemoteHttp,
                ArtifactProvenanceV3::SourceBuild => ArtifactSource::SourceBuild,
                ArtifactProvenanceV3::ToolchainGenerated => ArtifactSource::ExistingSfmCacheUnknown,
            },
            repository: artifact.repository_id.clone(),
            url: artifact.url.clone(),
            cache_path: artifact.cache_path.clone(),
            original_path: None,
            source_relative_path: None,
            source_git: artifact.source_git.clone(),
            source_build: artifact.source_build.clone(),
            hash: artifact.hash,
            weak: artifact.weak.as_ref().map(|weak| WeakArtifactValidation {
                metadata_path: weak.metadata_path.clone(),
                mod_id: weak.mod_id.clone(),
                version: weak.version.clone(),
            }),
        })
        .collect();
    Ok(ArtifactLockfile {
        neoform: lockfile.neoform.clone(),
        schema_version: 2,
        minecraft_version: minecraft_version.to_owned(),
        maven_cache_dir: maven_cache_dir.to_path_buf(),
        allow_local_artifact_cache: lockfile.policy.allow_local_artifact_cache,
        repositories: lockfile
            .repositories
            .iter()
            .map(|repository| Repository {
                name: repository.id.clone(),
                url: repository.url.clone(),
            })
            .collect(),
        dependencies,
        artifacts,
    })
}

fn projected_configurations(
    scopes: &[toolchain_lockfile_schema::version::v3::DependencyScopeV3],
    coordinate: &MavenCoordinate,
) -> Vec<&'static str> {
    use crate::toolchain_lockfile_schema::version::v3::DependencyScopeV3;

    let scopes: BTreeSet<_> = scopes.iter().copied().collect();
    let mut configurations = Vec::new();
    if scopes.contains(&DependencyScopeV3::AnnotationProcessor) {
        configurations.push("annotationProcessor");
    }
    if scopes.contains(&DependencyScopeV3::Codegen)
        && coordinate.group == "org.antlr"
        && coordinate.artifact == "antlr4"
    {
        configurations.push("antlr");
    }
    if scopes.contains(&DependencyScopeV3::Bundle) {
        configurations.push("jarJar");
    }
    project_scope_pair(
        &scopes,
        DependencyScopeV3::Compile,
        DependencyScopeV3::Runtime,
        "compileOnly",
        "runtimeOnly",
        "implementation",
        &mut configurations,
    );
    project_scope_pair(
        &scopes,
        DependencyScopeV3::GametestCompile,
        DependencyScopeV3::GametestRuntime,
        "gametestCompileOnly",
        "gametestRuntimeOnly",
        "gametestImplementation",
        &mut configurations,
    );
    project_scope_pair(
        &scopes,
        DependencyScopeV3::TestCompile,
        DependencyScopeV3::TestRuntime,
        "testCompileOnly",
        "testRuntimeOnly",
        "testImplementation",
        &mut configurations,
    );
    if scopes.contains(&DependencyScopeV3::TestAnnotationProcessor) {
        configurations.push("testAnnotationProcessor");
    }
    configurations
}

fn project_scope_pair(
    scopes: &BTreeSet<toolchain_lockfile_schema::version::v3::DependencyScopeV3>,
    compile_scope: toolchain_lockfile_schema::version::v3::DependencyScopeV3,
    runtime_scope: toolchain_lockfile_schema::version::v3::DependencyScopeV3,
    compile_only: &'static str,
    runtime_only: &'static str,
    combined: &'static str,
    configurations: &mut Vec<&'static str>,
) {
    match (
        scopes.contains(&compile_scope),
        scopes.contains(&runtime_scope),
    ) {
        (true, true) => configurations.push(combined),
        (true, false) => configurations.push(compile_only),
        (false, true) => configurations.push(runtime_only),
        (false, false) => {}
    }
}

fn build_graph(
    minecraft_version: &str,
    rust_output_jar: &Path,
    dependencies: &[DependencyPlan],
    loader_toolchain: &LoaderToolchainPlan,
) -> Vec<GraphNode> {
    let mut graph = vec![
        graph_ready(
            "resolve-project-config",
            vec!["gradle.properties", "versioned Gradle fragments"],
            vec!["build/sfm-toolchain/state/last-plan.json"],
        ),
        graph_ready(
            "resolve-maven-and-minecraft-inputs",
            vec![
                "Maven repositories",
                VERSION_MANIFEST_URL,
                "sfm-toolchain.lock.json",
            ],
            vec!["$sfm-cache/maven", "$sfm-cache/minecraft"],
        ),
    ];

    if loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        graph.push(graph_planned(
            "execute-neoform-userdev",
            "NeoForm userdev inputs are detected; execution support still needs implementation",
            vec![&loader_toolchain.userdev_coordinate],
            vec!["build/sfm-toolchain/neoform"],
        ));
    } else {
        graph.push(graph_planned(
            "execute-mcp-config-joined",
            "MCPConfig joined runtime inputs will be fingerprinted before execution",
            vec![
                &format!("Minecraft {minecraft_version} client/server jars"),
                "MCPConfig config.json",
            ],
            vec!["build/sfm-toolchain/mcp/joined"],
        ));
        graph.push(graph_planned(
            "execute-forge-userdev",
            "Forge userdev inputs will be fingerprinted before execution",
            vec![
                &loader_toolchain.userdev_coordinate,
                "MCPConfig joined outputs",
            ],
            vec!["build/sfm-toolchain/forge"],
        ));
    }

    graph.extend([
        graph_planned(
            "deobfuscate-mod-dependencies",
            "fg.deobf dependency jars will be remapped into SFM-owned cache",
            vec![&format!(
                "{} active fg.deobf dependencies",
                dependencies.len()
            )],
            vec!["build/sfm-toolchain/dependencies"],
        ),
        graph_planned(
            "compile-project",
            "Project sources, resources, classpath, and processors will be fingerprinted before javac",
            vec![
                "src/main/java",
                "src/main/antlr",
                "src/main/resources",
                "mapped Forge/Minecraft jar",
            ],
            vec!["build/sfm-toolchain/project/classes"],
        ),
        graph_planned(
            "package-and-reobfuscate-jar",
            "Development jar and reobfuscation mappings will be fingerprinted before packaging",
            vec!["compiled classes", "expanded resources", "MCP mappings"],
            vec![&rust_output_jar.display().to_string()],
        ),
    ]);

    graph
}

fn graph_ready(id: &str, inputs: Vec<&str>, outputs: Vec<&str>) -> GraphNode {
    GraphNode {
        id: id.to_string(),
        kind: "planning".to_string(),
        status: NodeStatus::Ready,
        inputs: inputs.into_iter().map(str::to_string).collect(),
        outputs: outputs.into_iter().map(str::to_string).collect(),
        rebuild_reason: "Planner inputs were read during this invocation".to_string(),
    }
}

fn graph_planned(id: &str, reason: &str, inputs: Vec<&str>, outputs: Vec<&str>) -> GraphNode {
    GraphNode {
        id: id.to_string(),
        kind: "execution".to_string(),
        status: NodeStatus::Planned,
        inputs: inputs.into_iter().map(str::to_string).collect(),
        outputs: outputs.into_iter().map(str::to_string).collect(),
        rebuild_reason: reason.to_string(),
    }
}

fn project_namespace(
    target: &BuildProjectIdentity,
    major: u32,
    include_projection: bool,
) -> eyre::Result<String> {
    let (projection, development) = if let Some(project) = target.named_project() {
        (project.project().receipt().projection_key.as_str(), false)
    } else if let Some(dev) = target.development_target() {
        (dev.receipt.projection_key.as_str(), true)
    } else {
        eyre::bail!("Named compiler cache requires a catalog projection");
    };
    source_projection::ProjectionName::validate(projection)?;
    let sdk = format!(
        "{}-{}-jdk{major}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let route = if development {
        format!("development/{sdk}")
    } else {
        sdk
    };
    Ok(if include_projection {
        format!("{projection}/{route}")
    } else {
        route
    })
}

/// Two unrelated checkouts may have the same last component. Reserve their short
/// names under the external cache; the checkout-local default needs no registry.
fn shared_checkout_label(
    cache_root: &Path,
    repository: &Path,
    cancel: &CancellationToken,
) -> eyre::Result<String> {
    let directory = cache_root.join("worktrees");
    super::build_snapshot_receipt::ensure_owned_directory(cache_root, &directory)?;
    let repository = dunce::simplified(repository);
    let owner = repository
        .to_str()
        .ok_or_else(|| eyre::eyre!("Checkout path is not Unicode"))?;
    let leaf = repository
        .file_name()
        .and_then(|p| p.to_str())
        .unwrap_or("checkout");
    let leaf = leaf
        .bytes()
        .take(48)
        .map(|b| {
            if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' {
                char::from(b)
            } else {
                '_'
            }
        })
        .collect::<String>();
    let stem = format!("wt-{leaf}");
    let _lock = ArtifactLock::acquire_with_cancellation(
        directory.join("checkout-names.lock"),
        "assign checkout name",
        cancel.clone(),
    )?;
    for ordinal in 1..=65536 {
        let name = if ordinal == 1 {
            stem.clone()
        } else {
            format!("{stem}-{ordinal}")
        };
        let marker = directory.join(format!("{name}.path"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&marker)
        {
            Ok(mut file) => {
                file.write_all(owner.as_bytes())?;
                file.sync_data()?;
                return Ok(name);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let info = fs::symlink_metadata(&marker)?;
                eyre::ensure!(
                    info.is_file()
                        && !source_projection::candidate_lock::is_reparse(&info)
                        && info.len() <= 131072,
                    "Invalid shared checkout marker"
                );
                if fs::read(&marker)? == owner.as_bytes() {
                    return Ok(name);
                }
            }
            Err(error) => return Err(error.into()),
        }
    }
    eyre::bail!("Too many checkouts with the same directory name")
}

fn prepare_named_project_cache(
    target: &BuildProjectIdentity,
    java: &JavaPlan,
    sdk: &str,
    loader: &LoaderToolchainPlan,
    minecraft_version: &str,
    options: &NativePlanningOptions,
    cancellation: &CancellationToken,
) -> eyre::Result<PathBuf> {
    let root = options.derived_cache_root.as_deref();
    let directory = project_namespace(target, java.major_version, root.is_some())?;
    let directory =
        isolated_project_cache_key(&directory, options.isolated_project_cache.as_deref())?;
    let (base, destination) = if let Some(root) = root {
        let base = root.path().join("projects");
        let repository = dunce::simplified(target.repository_root());
        let path = if dunce::simplified(root.path()) == repository.join("sfm-toolchain-data") {
            base.join(&directory)
        } else {
            let checkout = shared_checkout_label(root.path(), repository, cancellation)?;
            root.path()
                .join("worktrees")
                .join(checkout)
                .join("projects")
                .join(&directory)
        };
        (base, path)
    } else {
        let project = target.minecraft_dir();
        let relative = format!("build/sfm-toolchain/native-project/{directory}");
        source_projection::native_project_target::inspect_cache_ancestors(&project, &relative)?;
        (
            project.join("build/sfm-toolchain/native-project"),
            project.join(relative),
        )
    };
    if !destination.try_exists()?
        && base.try_exists()?
        && fs::read_dir(&base)?.any(|child| {
            child.is_ok_and(|child| {
                let name = child.file_name();
                name.to_str().is_some_and(|name| {
                    name.len() == 64 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
            })
        })
    {
        // Calculate the retired namespace only while adopting an existing workspace.
        let old = if root.is_some() {
            legacy_overridden_project_namespace(target, sdk)?
        } else {
            let owner = if let Some(project) = target.named_project() {
                project.receipt().preparation_identity()?
            } else {
                target
                    .development_target()
                    .expect("catalog target")
                    .cache_identity
                    .clone()
            };
            source_projection::provenance::sha256(format!("{owner}\n{sdk}").as_bytes())
        };
        #[cfg(target_os = "linux")]
        let old = if root.is_some()
            && matches!(target, BuildProjectIdentity::Catalog { .. })
            && target
                .named_project()
                .is_some_and(|project| named_forge_compile_recipe_for_project(project).is_ok())
        {
            source_projection::provenance::sha256(
                format!("sfm:linux_forge_project@1\n{old}\n").as_bytes(),
            )
        } else {
            old
        };
        let old = development_forge_preparation_key(&old, target, loader, minecraft_version);
        let old = if root.is_some()
            && let Some(label) = options.isolated_project_cache.as_deref()
        {
            source_projection::provenance::sha256(
                format!("sfm:isolated_project_cache@1\n{old}\n{label}\n").as_bytes(),
            )
        } else {
            old
        };
        let old_name = old.trim_start_matches("sha256:");
        let previous = base.join(old_name);
        if previous.try_exists()? {
            source_projection::native_project_target::inspect_cache_ancestors(&base, old_name)?;
            let parent = destination.parent().expect("nested named project path");
            super::build_snapshot_receipt::ensure_owned_directory(
                root.map_or(base.as_path(), |r| r.path()),
                parent,
            )?;
            #[cfg(any(windows, target_os = "linux"))]
            let _guard = super::local_dependency_cache::lease_artifact_ancestors(parent)?;
            match fs::rename(&previous, &destination) {
                Ok(()) => {
                    tracing::info!(from = %previous.display(), to = %destination.display(), "Migrated project build state")
                }
                Err(_) if destination.try_exists()? => (),
                Err(error) => return Err(error.into()),
            }
        }
    }
    if let Some(root) = root {
        let relative = destination
            .strip_prefix(root.path())?
            .to_string_lossy()
            .replace('\\', "/");
        return root.prepare_directory(&relative, cancellation);
    }
    Ok(destination)
}

fn legacy_overridden_project_namespace(
    target: &BuildProjectIdentity,
    sdk: &str,
) -> eyre::Result<String> {
    let (projection, recipe, lock) = match target {
        BuildProjectIdentity::Catalog { frozen } => (
            frozen.project().receipt().projection_key.as_str(),
            frozen.receipt().released_inputs.recipe_id.as_str(),
            frozen.receipt().prepared_inputs.source_lock_sha256.as_str(),
        ),
        BuildProjectIdentity::CatalogAdmitted { inputs } => (
            inputs.project().project().receipt().projection_key.as_str(),
            inputs
                .project()
                .receipt()
                .released_inputs
                .recipe_id
                .as_str(),
            inputs
                .project()
                .receipt()
                .prepared_inputs
                .source_lock_sha256
                .as_str(),
        ),
        BuildProjectIdentity::Development { target, .. } => (
            target.receipt.projection_key.as_str(),
            target.receipt.dependency_profile.as_str(),
            target.receipt.lockfile_sha256.as_str(),
        ),
        BuildProjectIdentity::Worktree { .. } => {
            eyre::bail!("Derived cache override requires an exact catalog owner")
        }
    };
    let project = target.minecraft_dir();
    let descriptor = (
        "sfm:native_derived_project_namespace@1",
        (
            target
                .repository_root()
                .to_str()
                .ok_or_else(|| eyre::eyre!("Repository path is not Unicode"))?,
            project
                .to_str()
                .ok_or_else(|| eyre::eyre!("Project path is not Unicode"))?,
        ),
        (projection, recipe, lock),
        sdk,
    );
    Ok(source_projection::provenance::sha256(
        facet_json::to_string(&descriptor)?.as_bytes(),
    ))
}

fn isolated_project_cache_key(base: &str, label: Option<&str>) -> eyre::Result<String> {
    let Some(label) = label else {
        return Ok(base.to_owned());
    };
    eyre::ensure!(
        !label.is_empty()
            && label.len() <= 64
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')),
        "isolated project cache label must be 1-64 ASCII letters, digits, '-' or '_'"
    );
    Ok(format!("{base}/isolated-{label}"))
}

#[test]
fn isolated_project_cache_key_is_stable_and_separate() -> eyre::Result<()> {
    let base = "sfm-dev/mc-1.19.2/windows-jdk17";
    assert_eq!(isolated_project_cache_key(base, None)?, base);
    let first = isolated_project_cache_key(base, Some("empty_build_1"))?;
    assert_eq!(
        first,
        isolated_project_cache_key(base, Some("empty_build_1"))?
    );
    assert_ne!(first, base);
    assert_ne!(
        first,
        isolated_project_cache_key(base, Some("empty_build_2"))?
    );
    for invalid in ["", "../escape", "with space", "é"] {
        assert!(isolated_project_cache_key(base, Some(invalid)).is_err());
    }
    assert!(isolated_project_cache_key(base, Some(&"x".repeat(65))).is_err());
    Ok(())
}
#[test]
fn derived_cache_namespace_survives_sfm_edits_but_changes_with_sdk_selection() -> eyre::Result<()> {
    use crate::source_projection::core_inputs::CORE_ROOT;
    use crate::source_projection::frozen_recipe_project::prepare_frozen_recipe_project_with_witness_loader;

    let (fixture, original) =
        super::nfrt_launch_contract::tests::project_fixture("1.20.3", "release")?;
    let key = original.project().receipt().projection_key.clone();
    let recipe = original.receipt().released_inputs.recipe_id.clone();
    let preparation = original.receipt().preparation_identity()?;
    let project_root = original.project().project_root().to_path_buf();
    let identity = BuildProjectIdentity::Catalog {
        frozen: Arc::new(original),
    };
    let before = project_namespace(&identity, 17, true)?;
    drop(identity);
    fs::write(
        fixture
            .repository()
            .join(CORE_ROOT)
            .join("src/main/java/Shared.java"),
        b"package proof;\nclass Shared { int edited; }\n",
    )?;
    let collected = fixture.collect(&key)?;
    let repository = fs::canonicalize(fixture.repository())?;
    let output = project_root.join("src/main/java/Shared.java");
    let relative = output
        .strip_prefix(&repository)?
        .to_str()
        .expect("fixture path is Unicode")
        .replace('\\', "/");
    let rendered = crate::source_projection::manifestation::RenderedProjection {
        key: key.clone(),
        root: project_root,
        artifacts: collected.artifacts().clone(),
        removed: BTreeSet::new(),
    };
    // This test explicitly edits one authored fixture source, then permits only
    // its known temporary projection output to be replaced. Ordinary fixture
    // publication and production contributor-edit protection stay unchanged.
    let report = crate::source_projection::manifestation::manifest_selected(
        &repository,
        &[rendered],
        &Some(Some(relative.clone())),
        false,
    )?;
    assert_eq!(report.changed, vec![relative]);
    let changed = prepare_frozen_recipe_project_with_witness_loader(
        collected.check_current()?,
        &recipe,
        false,
        |_| Ok(BTreeMap::new()),
    )?;
    assert_ne!(changed.receipt().preparation_identity()?, preparation);
    let changed = BuildProjectIdentity::Catalog {
        frozen: Arc::new(changed),
    };
    assert_eq!(project_namespace(&changed, 17, true)?, before);
    assert_ne!(project_namespace(&changed, 21, true)?, before);
    Ok(())
}

#[test]
fn derived_cache_namespaces_separate_two_projections_of_the_same_minecraft_version()
-> eyre::Result<()> {
    use crate::source_projection::core_catalog::CoreCatalog;
    use crate::source_projection::frozen_recipe_project::prepare_frozen_recipe_project_with_witness_loader;
    use crate::source_projection::projection_definitions::CATALOG_PATH;

    let (fixture, original) =
        super::nfrt_launch_contract::tests::project_fixture("1.20.3", "release")?;
    let key = original.project().receipt().projection_key.clone();
    let recipe = original.receipt().released_inputs.recipe_id.clone();
    let original = BuildProjectIdentity::Catalog {
        frozen: Arc::new(original),
    };
    let before = project_namespace(&original, 17, true)?;
    let mut loaded = CoreCatalog::load(fixture.repository(), fixture.repository())?;
    let entry = loaded
        .catalog
        .0
        .get(&key)
        .expect("original fixture entry")
        .clone();
    let alternate = "published/alternate/same-minecraft";
    loaded.catalog.0.insert(alternate.to_owned(), entry);
    fs::write(
        fixture.repository().join(CATALOG_PATH),
        loaded.to_document_json()?,
    )?;
    fixture.publish(alternate);
    let alternate = prepare_frozen_recipe_project_with_witness_loader(
        fixture.collect(alternate)?.check_current()?,
        &recipe,
        false,
        |_| Ok(BTreeMap::new()),
    )?;
    let alternate = BuildProjectIdentity::Catalog {
        frozen: Arc::new(alternate),
    };
    assert_ne!(alternate.minecraft_dir(), original.minecraft_dir());
    assert_eq!(
        alternate
            .named_project()
            .unwrap()
            .receipt()
            .ownership
            .target_id,
        original
            .named_project()
            .unwrap()
            .receipt()
            .ownership
            .target_id
    );
    assert_ne!(project_namespace(&alternate, 17, true)?, before);
    Ok(())
}

// Wrap each existing route's key, preserving its source/SDK authority while
// keeping the Windows working-directory component at its original 64 hex bytes.
fn development_forge_preparation_key(
    legacy_key: &str,
    target: &BuildProjectIdentity,
    loader: &LoaderToolchainPlan,
    minecraft_version: &str,
) -> String {
    forge_preparation_project_key(
        legacy_key,
        cfg!(windows),
        target.development_target().is_some(),
        &loader.kind,
        minecraft_version,
    )
}

fn forge_preparation_project_key(
    legacy_key: &str,
    windows: bool,
    development: bool,
    loader: &LoaderToolchainKind,
    minecraft_version: &str,
) -> String {
    if windows
        && development
        && *loader == LoaderToolchainKind::ForgeGradleForge
        && minecraft_version == "1.19.2"
    {
        source_projection::provenance::sha256(
            format!("sfm:development_forge_preparation_namespace@2\n{legacy_key}").as_bytes(),
        )
    } else {
        legacy_key.to_owned()
    }
}

#[cfg(test)]
#[path = "development_forge_preparation_key_tests.rs"]
mod development_forge_preparation_key_tests;
