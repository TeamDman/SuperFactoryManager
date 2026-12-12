use super::artifact_portability::artifact_portability_audit;
use super::artifact_portability::enforce_portable_artifacts;
use super::build_graph::build_graph;
use super::dependencies::add_transitive_runtime_dependency_plans;
use super::dependencies::core_coordinates;
use super::dependencies::project_v3_artifact_lockfile;
use super::dependencies::project_v3_dependencies;
use super::dependencies::should_plan_project_dependency;
use super::project_cache::prepare_named_project_cache;
use super::toolchain::read_forge_userdev;
use super::toolchain::read_mcp_config;
use super::toolchain::resolve_loader_toolchain;
use super::toolchain::resolve_mapping_settings;
use super::toolchain::resolve_minecraft_plan;
use super::toolchain_cache::selected_common_toolchain_cache_dir;
use crate::branch_targets::MinecraftVersion;
use crate::cancellation::CancellationToken;
use crate::jar_build::ArtifactId;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::BuildMode;
use crate::jar_build::dev_stat_hash_cache::DevStatHashCache;
use crate::jar_build::engine::ArtifactPortabilityAudit;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::BuildProjectIdentity;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::NativePlanningOptions;
use crate::jar_build::engine::engine_mappings_compare_artifacts::gradle_output_jar_path;
use crate::jar_build::engine::engine_mappings_compare_artifacts::read_java_toolchain_release;
use crate::jar_build::engine::engine_mappings_compare_artifacts::read_properties;
use crate::jar_build::engine::engine_mappings_compare_artifacts::required_java_runtime_major;
use crate::jar_build::engine::engine_mappings_compare_artifacts::required_property;
use crate::jar_build::engine::engine_mappings_compare_artifacts::rust_output_jar_path;
use crate::jar_build::engine::existing_named_candidate;
use crate::jar_build::engine::fresh_jar_output::FreshJarOutput;
use crate::jar_build::engine::fresh_jar_output::resolve as resolve_fresh_jar_output;
use crate::jar_build::engine::java_plan_from_resolution;
use crate::jar_build::engine::named_sdk_identity;
use crate::jar_build::engine::refuse_named_sdk_jvm_overrides;
use crate::jar_build::engine::resolve::Resolver;
use crate::jar_build::engine::resolve_catalog_minecraft_plan;
use crate::jar_build::engine::resolve_checked_java_home;
use crate::jar_build::engine::resolve_development_minecraft_plan;
use crate::jar_build::java_trust::JavaTrust;
use crate::jdk;
use crate::toolchain_lockfile_schema;
use eyre::Context;
use eyre::Result;
use sfm_lockfile::Repository;
use std::fs;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[expect(
    clippy::too_many_lines,
    reason = "The planner is a single orchestration pass over project inputs."
)]
pub(in crate::jar_build::engine) fn create_plan_for_project(
    options: &NativePlanningOptions,
    target: &BuildProjectIdentity,
    cancellation_token: &CancellationToken,
) -> Result<BuildPlan> {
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
            || (options.derived_cache_root.is_some() && target.is_catalog_owned()),
        "isolated project cache requires a guarded catalog projection"
    );
    target.recheck()?;
    cancellation_token.bail_if_cancelled()?;
    let (worktree_path, minecraft_dir, properties_path) = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "plan_resolve_project_paths")
            .entered();
        let worktree_path = target.repository_root().to_path_buf();
        let minecraft_dir = target.minecraft_dir();
        let properties_path = minecraft_dir.join("gradle.properties");
        (worktree_path, minecraft_dir, properties_path)
    };
    let properties = {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "plan_read_properties").entered();
        read_properties(&properties_path)?
    };

    let (
        minecraft_version,
        loader_version,
        mapping_channel,
        mapping_version,
        mod_name,
        mod_version,
    ) = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "plan_read_project_settings")
            .entered();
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
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "plan_compute_cache_paths").entered();
        let gradle_output_jar =
            gradle_output_jar_path(&minecraft_dir, mod_name, minecraft_version, mod_version);
        let default_output =
            rust_output_jar_path(&minecraft_dir, mod_name, minecraft_version, mod_version);
        let rust_output_jar = match options.output_name.as_deref() {
            Some(name) => {
                let output = resolve_fresh_jar_output(
                    &minecraft_dir,
                    name,
                    &default_output,
                    &gradle_output_jar,
                )?;
                if !options.reuse_named_candidate
                    || !existing_named_candidate(&minecraft_dir, &output)?
                {
                    FreshJarOutput::prepare(&minecraft_dir, &output)?;
                }
                output
            }
            None => default_output,
        };
        let cache_dir = if target.is_catalog_owned() {
            minecraft_dir.join("build").join("sfm-native")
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
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "plan_create_cache_dirs").entered();
        fs::create_dir_all(&state_dir)?;
        fs::create_dir_all(&maven_cache_dir)?;
        fs::create_dir_all(&minecraft_version_cache_dir)?;
        fs::create_dir_all(&minecraft_assets_dir)?;
        fs::create_dir_all(&minecraft_libraries_dir)?;
    }
    cancellation_token.bail_if_cancelled()?;
    let (existing_lockfile, lockfile, repositories, dependencies, jdk_pins) = {
        let (v3_lockfile, jdk_pins) = {
            let input = fs::read_to_string(&lockfile_path)
                .wrap_err_with(|| format!("Failed to read {}", lockfile_path.display()))?;
            toolchain_lockfile_schema::read_current_with_jdk_pins(&input)
                .wrap_err_with(|| format!("Failed to load {}", lockfile_path.display()))?
        };
        let existing_lockfile = {
            let _span = tracing::debug_span!(
                target: ENGINE_TRACE_TARGET,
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
            let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "plan_load_repositories")
                .entered();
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
            target: ENGINE_TRACE_TARGET,
            "plan_create_resolver",
            repository_count = repositories.len(),
            has_lockfile = lockfile.is_some(),
            has_materialization_lockfile = existing_lockfile.is_some(),
            artifact_source_count = options.artifacts.artifact_sources.len(),
        )
        .entered();
        let resolver = Resolver::new(
            maven_cache_dir.clone(),
            repositories.clone(),
            options.refresh,
            options.artifacts.allow_local_artifact_cache,
            options.artifacts.artifact_sources.clone(),
            lockfile.clone(),
            existing_lockfile.clone(),
            cancellation_token.clone(),
        )?;
        if target.is_catalog_owned() {
            resolver.require_immutable_catalog()?
        } else {
            resolver
        }
    }
    .with_cache_owner(options.derived_cache_root.clone())
    .with_build_environment(&options.host, &options.java_trust)
    .with_dev_stat_cache(
        (!options.refresh && !target.is_catalog_release())
            .then(|| DevStatHashCache::for_common_cache_dir(&common_cache_dir)),
    );
    cancellation_token.bail_if_cancelled()?;

    let loader_toolchain = {
        let _span = tracing::debug_span!(
            target: ENGINE_TRACE_TARGET,
            "plan_resolve_loader_toolchain",
            dependency_count = dependencies.len(),
        )
        .entered();
        resolve_loader_toolchain(&dependencies, minecraft_version, loader_version)?
    };
    cancellation_token.bail_if_cancelled()?;
    let (java_release, java) = {
        let _span = tracing::debug_span!(
            target: ENGINE_TRACE_TARGET,
            "plan_resolve_java",
            has_java_home = options.java_home.is_some(),
        )
        .entered();
        let java_release = read_java_toolchain_release(&minecraft_dir, minecraft_version)?;
        let required_java = required_java_runtime_major(&loader_toolchain, java_release);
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
        .map(JavaTrust::identity);
    if target.is_catalog_owned() {
        target.recheck()?;
        let sdk_identity = named_sdk_identity(&java)?;
        cache_dir = prepare_named_project_cache(target, options.isolated_project_cache.as_deref())?;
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
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "plan_resolve_loader_artifacts", loader_kind = ?loader_toolchain.kind)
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
            target: ENGINE_TRACE_TARGET,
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
        )?
    };
    {
        let _span = tracing::debug_span!(
            target: ENGINE_TRACE_TARGET,
            "plan_resolve_core_artifacts",
            artifact_count = core_coordinates.len(),
        )
        .entered();
        artifacts.extend(resolver.resolve_artifacts(core_coordinates)?);
    };

    let minecraft = {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "plan_resolve_minecraft_inputs")
                .entered();
        if let BuildProjectIdentity::Catalog { project, target } = target {
            if loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
                resolve_development_minecraft_plan(
                    options.derived_cache_root.as_deref(),
                    project,
                    &target.receipt.dependency_profile,
                    &minecraft_cache_dir,
                    &resolver.client,
                    cancellation_token,
                )?
            } else if let Some(pinned) = resolve_catalog_minecraft_plan(
                options.derived_cache_root.as_deref(),
                project,
                &minecraft_cache_dir,
                &resolver.client,
                cancellation_token,
            )? {
                pinned
            } else {
                resolve_minecraft_plan(
                    options.derived_cache_root.as_deref(),
                    &minecraft_cache_dir,
                    &resolver.client,
                    minecraft_version,
                    cancellation_token,
                )?
            }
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
            target: ENGINE_TRACE_TARGET,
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
                target: ENGINE_TRACE_TARGET,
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
            target: ENGINE_TRACE_TARGET,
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
            target: ENGINE_TRACE_TARGET,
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
            allow_local_artifact_cache: options.artifacts.allow_local_artifact_cache,
            artifact_sources: options.artifacts.artifact_sources.clone(),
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
            catalog_project: target.catalog_target().map(|target| target.receipt.clone()),
            identity: target.clone(),
            cache_owner: options.derived_cache_root.clone(),
            derived_cache_root: options
                .derived_cache_root
                .as_ref()
                .map(|root| root.path().to_path_buf()),
            pinned_sdk: options.pinned_sdk.clone(),
            sdk_rechecked_once: Arc::new(AtomicBool::new(false)),
        }
    };
    {
        let _span = tracing::debug_span!(
            target: ENGINE_TRACE_TARGET,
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
            target: ENGINE_TRACE_TARGET,
            "plan_finalize",
            require_portable_artifacts = options.artifacts.require_portable_artifacts,
            fresh_slate_portable = plan.artifact_portability.fresh_slate_portable,
        )
        .entered();
        if !plan.artifact_portability.fresh_slate_portable {
            plan.warnings.push(format!(
                "Artifact portability audit found {} non-portable artifact(s); use --require-portable-artifacts to make this a hard failure.",
                plan.artifact_portability.non_portable_artifacts
            ));
        }
        if options.artifacts.require_portable_artifacts {
            enforce_portable_artifacts(&plan)?;
        }
    }
    Ok(plan)
}
