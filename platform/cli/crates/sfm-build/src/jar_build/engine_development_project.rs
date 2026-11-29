// Captured schema-4 development inputs are not released schema-2 recipes.
// Keep the checked owner alive throughout planning and execution.
use crate::source_projection::native_project_target::NativeProjectReceipt;
#[derive(Debug, Facet)]
pub struct DevelopmentBuildReport {
    schema: String,
    preparation: NativeProjectReceipt,
    java_release: u32,
    tool_jvm_major: u32,
    actual_sdk_identity: String,
    #[facet(proxy = JsonPath)]
    cache_dir: PathBuf,
    #[facet(proxy = JsonPath)]
    output_jar: PathBuf,
    compilation: String,
    jar_packaging: String,
    application_execution: String,
    immutable_source_lock: bool,
}

fn prepare_catalog_identity(
    project: CatalogOwnedProject,
    profile: &str,
) -> eyre::Result<BuildProjectIdentity> {
    use crate::source_projection::native_project_target::NativeProjectTarget;
    use crate::source_projection::native_project_target::development_native_loader;
    let loader = development_native_loader(
        &project.receipt().target_id,
        &project.receipt().minecraft_version,
    )?;
    eyre::ensure!(
        project.receipt().loader == loader,
        "catalog loader mismatch"
    );
    let target = NativeProjectTarget::from_checked_project(&project, profile)?;
    #[cfg(any(windows, target_os = "linux"))]
    if !matches!(
        project.receipt().target_id.as_str(),
        "1.19.2" | "1.19.4" | "1.20" | "1.20.1"
    ) {
        // Validate the actual NeoForm profile/tool parents before planning effects.
        development_neoform_source(&project, profile)?;
    }
    eyre::ensure!(
        target.receipt.authored_source_inventory_sha256
            == project.receipt().authored_source_inventory_sha256
            && target.receipt.context_identity == project.receipt().context_identity,
        "catalog preflight lost its checked source owner"
    );
    Ok(BuildProjectIdentity::Catalog {
        project: Arc::new(project),
        target: Arc::new(target),
    })
}

fn ensure_projection_client_plan(plan: &BuildPlan) -> eyre::Result<()> {
    eyre::ensure!(
        plan.identity.is_catalog_owned(),
        "client launch requires a catalog projection"
    );
    if plan.loader_toolchain.kind != LoaderToolchainKind::NeoGradleUserdev {
        ensure_forge_gradle_execution_supported(plan)?;
    }
    plan.recheck_named_inputs()?;
    plan.recheck_named_sdk()
}

fn ensure_projection_smoke_supported(kind: RunKind, has_harness: bool) -> eyre::Result<()> {
    eyre::ensure!(
        !matches!(kind, RunKind::ClientSmoke) || has_harness,
        "--smoke requires the smoke harness in the selected projection; launch this projection without --smoke"
    );
    Ok(())
}

#[cfg(test)]
mod projection_client_launch_tests {
    use super::*;

    #[test]
    fn historical_clients_need_no_smoke_hook_but_smoke_mode_does() {
        assert!(ensure_projection_smoke_supported(RunKind::Client, false).is_ok());
        assert!(ensure_projection_smoke_supported(RunKind::ClientSmoke, false).is_err());
        assert!(ensure_projection_smoke_supported(RunKind::ClientSmoke, true).is_ok());
    }
}

/// # Errors
/// Returns an error if the development projection or one of its build inputs fails validation or preparation.
pub fn invoke_development_project(
    project: CatalogOwnedProject,
    profile: &str,
    options: &NamedCompileOptions,
    package: bool,
    output_name: Option<&str>,
    cancellation: &CancellationToken,
) -> eyre::Result<DevelopmentBuildReport> {
    preflight_named_jar_output_name(output_name)?;
    eyre::ensure!(
        !package || options.isolated_project_cache.is_none(),
        "isolated project cache is compile-only"
    );
    let identity = prepare_catalog_identity(project, profile)?;
    let preparation = identity
        .catalog_target()
        .ok_or_else(|| eyre::eyre!("catalog identity lost its profile receipt"))?
        .receipt
        .clone();
    eyre::ensure!(
        !options.rebuild_shared_mcp
            || (!package
                && options.isolated_project_cache.is_some()
                && preparation.target_id == "1.19.2"
                && preparation.minecraft_version == "1.19.2"),
        "shared MCP rebuild requires isolated dev 1.19.2 compile"
    );
    let derived_cache_root = selected_named_cache_owner(options, &identity, cancellation)?;
    let planning = NativePlanningOptions {
        cache_home: options.cache_home.clone(),
        host: options.host.clone(),
        java_trust: options.java_trust.clone(),
        output_name: output_name.map(str::to_owned),
        reuse_named_candidate: false,
        derived_cache_root,
        pinned_sdk: options.pinned_sdk.clone(),
        isolated_project_cache: options.isolated_project_cache.clone(),
        mode: BuildMode::Build,
        java_home: Some(options.java_home.clone()),
        refresh: false,
        allow_local_artifact_cache: false,
        artifact_sources: Vec::new(),
        require_portable_artifacts: true,
    };
    let mut plan = create_plan_for_project(&planning, &identity, cancellation)?;
    plan.rebuild_shared_mcp = options.rebuild_shared_mcp;
    plan.recheck_named_inputs()?;
    plan.recheck_named_sdk()?;
    let path = build_cache_lock_path(&plan);
    let label = format!("{} catalog native cache", plan.target_label());
    let _build_lock_ancestry = native_cache_root::NativeCacheRoot::guard_artifact_parent_if_owned(
        planning.derived_cache_root.as_deref(),
        &path,
        cancellation,
    )?;
    let _lock = if options.wait_for_build_lock {
        ArtifactLock::acquire(&path, label)?
    } else {
        ArtifactLock::try_acquire(&path, label)?
            .ok_or_else(|| eyre::eyre!("catalog native cache is already locked"))?
    };
    plan.recheck_named_inputs()?;
    if package && (output_name.is_some() || identity.is_catalog_release()) {
        require_named_jar_output_absent(&plan.minecraft_dir, &plan.rust_output_jar)?;
    }
    write_last_plan_output(&plan)?;
    execute_build(
        &plan,
        options.explain_rebuild,
        if package {
            BuildTarget::Jar
        } else {
            BuildTarget::Compile
        },
        cancellation,
    )?;
    plan.recheck_named_inputs()?;
    plan.recheck_named_sdk()?;
    Ok(DevelopmentBuildReport {
        schema: "sfm:development_native_build@1".to_owned(),
        preparation,
        java_release: plan.java_release,
        tool_jvm_major: plan.java.major_version,
        actual_sdk_identity: plan.java.cache_identity(),
        cache_dir: plan.cache_dir.clone(),
        output_jar: plan.rust_output_jar.clone(),
        compilation: "completed".to_owned(),
        jar_packaging: if package {
            "completed"
        } else {
            "not_performed"
        }
        .to_owned(),
        application_execution: "not_performed".to_owned(),
        immutable_source_lock: true,
    })
}

#[cfg(test)]
mod development_project_tests {
    use super::*;
    use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
    use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;

    #[cfg(windows)]
    #[test]
    #[ignore = "manual tracing capture; the normal matrix test covers this workflow"]
    fn profile_development_matrix() -> eyre::Result<()> {
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        six_neoform_development_targets_enter_their_own_checked_native_identity()
    }

    #[cfg(windows)]
    #[test]
    fn six_neoform_development_targets_enter_their_own_checked_native_identity() -> eyre::Result<()>
    {
        let cases: [(&str, &str, &str, &[u8]); 6] = [
            (
                "1.20.2",
                "1.20.2",
                "20.2.86",
                crate::source_projection::core_release_project_role_fixtures::projected_test_lock(
                    "1.20.2", 4,
                ),
            ),
            (
                "1.20.3",
                "1.20.3",
                "20.3.8-beta",
                crate::source_projection::core_release_project_role_fixtures::projected_test_lock(
                    "1.20.3", 4,
                ),
            ),
            (
                "1.20.4",
                "1.20.4",
                "20.4.231",
                crate::source_projection::core_release_project_role_fixtures::projected_test_lock(
                    "1.20.4", 4,
                ),
            ),
            (
                "1.21.0",
                "1.21",
                "21.0.143",
                crate::source_projection::core_release_project_role_fixtures::projected_test_lock(
                    "1.21.0", 4,
                ),
            ),
            (
                "1.21.1",
                "1.21.1",
                "21.1.206",
                crate::source_projection::core_release_project_role_fixtures::projected_test_lock(
                    "1.21.1", 4,
                ),
            ),
            (
                "26.1.2",
                "26.1.2",
                "26.1.2.72",
                crate::source_projection::core_release_project_role_fixtures::projected_test_lock(
                    "26.1.2", 4,
                ),
            ),
        ];
        let mut fixture = Fixture::new();
        for (index, (target, minecraft, loader, raw)) in cases.into_iter().enumerate() {
            fixture.set_project_file_for(
                target,
                "sfm-toolchain.lock.json",
                "sfm-toolchain.lock.json",
                raw,
                false,
            )?;
            fixture.set_project_file_for(
                target,
                "gradle.properties",
                "gradle.properties",
                format!(
                    "minecraft_version={minecraft}\nneo_version={loader}\nmod_version=4.34.0\n"
                )
                .as_bytes(),
                false,
            )?;
            let key = Fixture::key(index + 4, "dev");
            fixture.publish(&key);
            let project = fixture.collect(&key)?.check_current()?;
            let identity = prepare_catalog_identity(project, NATIVE_DEPENDENCY_PROFILE)?;
            identity.recheck()?;
            assert!(identity.legacy_branch().is_none());
            assert_eq!(
                identity
                    .catalog_target()
                    .unwrap()
                    .receipt
                    .minecraft_version,
                minecraft
            );
            assert_eq!(
                identity.catalog_target().unwrap().receipt.lockfile_sha256,
                crate::source_projection::provenance::sha256(raw)
            );
            assert!(!identity.minecraft_dir().join("build").exists());
        }
        assert!(
            crate::source_projection::native_project_target::development_native_loader(
                "1.21.0", "1.21.0"
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn remaining_forge_development_targets_keep_their_captured_locks() -> eyre::Result<()> {
        let cases: [(&str, &str, &[u8]); 3] = [
            (
                "1.19.4",
                "45.0.42",
                crate::source_projection::core_release_project_role_fixtures::projected_test_lock(
                    "1.19.4", 4,
                ),
            ),
            (
                "1.20",
                "46.0.10",
                crate::source_projection::core_release_project_role_fixtures::projected_test_lock(
                    "1.20", 4,
                ),
            ),
            (
                "1.20.1",
                "47.1.65",
                crate::source_projection::core_release_project_role_fixtures::projected_test_lock(
                    "1.20.1", 4,
                ),
            ),
        ];
        let mut fixture = Fixture::new();
        for (index, (target, loader_version, lock)) in cases.into_iter().enumerate() {
            fixture.set_project_file_for(
                target,
                "sfm-toolchain.lock.json",
                "sfm-toolchain.lock.json",
                lock,
                false,
            )?;
            fixture.set_project_file_for(
                target,
                "gradle.properties",
                "gradle.properties",
                format!(
                    "minecraft_version={target}\nneo_version={loader_version}\nmod_version=4.34.0\n"
                )
                .as_bytes(),
                false,
            )?;
            let key = Fixture::key(index + 1, "dev");
            fixture.publish(&key);
            let checked = fixture.collect(&key)?.check_current()?;
            let identity = prepare_catalog_identity(checked, NATIVE_DEPENDENCY_PROFILE)?;
            identity.recheck()?;
            let target_receipt = &identity.catalog_target().unwrap().receipt;
            assert_eq!(target_receipt.minecraft_version, target);
            assert_eq!(
                target_receipt.lockfile_sha256,
                crate::source_projection::provenance::sha256(lock)
            );
            assert!(identity.legacy_branch().is_none());
            assert!(!identity.minecraft_dir().join("build").exists());
        }
        Ok(())
    }

    #[test]
    fn checked_development_owner_keeps_profile_cache_and_mutation_guards() -> eyre::Result<()> {
        let fixture = Fixture::new();
        let raw = crate::source_projection::core_release_project_role_fixtures::projected_test_lock(
            "1.19.2", 4,
        );
        let mut fixture = fixture;
        fixture.set_project_file_for(
            "1.19.2",
            "sfm-toolchain.lock.json",
            "sfm-toolchain.lock.json",
            raw,
            false,
        )?;
        let key = Fixture::key(0, "dev");
        fixture.publish(&key);
        let checked = fixture.collect(&key)?.check_current()?;
        let identity = prepare_catalog_identity(checked, NATIVE_DEPENDENCY_PROFILE)?;
        assert!(identity.is_catalog_owned());
        assert!(identity.legacy_branch().is_none());
        assert!(identity.catalog_target().is_some());
        identity.recheck()?;
        if let BuildProjectIdentity::Catalog { project, target } = &identity {
            let mut changed = target.as_ref().clone();
            changed.cache_identity.push('0');
            assert!(changed.recheck_with_project(project).is_err());
        }
        let root = identity.minecraft_dir();
        assert!(!root.join("build").exists());
        fs::write(root.join("sfm-toolchain.lock.json"), b"{}")?;
        assert!(identity.recheck().is_err());
        Ok(())
    }

    #[test]
    fn cli_development_snapshot_checks_once_and_keeps_normal_native_cache_identity()
    -> eyre::Result<()> {
        use crate::source_projection::catalog_owned_project::source_check_observation;
        use std::cell::RefCell;
        use std::rc::Rc;

        let mut fixture = Fixture::new_for_target("1.19.2");
        fixture.set_project_file_for(
            "1.19.2",
            "sfm-toolchain.lock.json",
            "sfm-toolchain.lock.json",
            crate::source_projection::core_release_project_role_fixtures::projected_test_lock(
                "1.19.2", 4,
            ),
            false,
        )?;
        let key = Fixture::key(0, "dev");
        let root = fixture.repository();
        let metadata = CatalogProjectMetadata::load(CoreCatalog::load(root, root)?)?;
        let mut previous_cache_identity = None;
        for skip in [false, true] {
            let checks = Rc::new(RefCell::new(Vec::new()));
            let observed = Rc::clone(&checks);
            let _observer =
                source_check_observation::install(move |check| observed.borrow_mut().push(check));
            let identity = checked_projection_identity(&metadata, &key, skip)?;
            for _ in 0..4 {
                identity.recheck()?;
            }
            if let BuildProjectIdentity::Catalog { project, target } = &identity {
                let mut changed = target.as_ref().clone();
                changed.cache_identity.push('0');
                assert!(changed.recheck_with_project(project).is_err());
            }
            assert_eq!(
                *checks.borrow(),
                if skip {
                    vec![]
                } else {
                    vec!["check_current", "authored"]
                }
            );
            let target = identity.catalog_target().unwrap();
            if let Some(previous) = &previous_cache_identity {
                assert_eq!(
                    &target.cache_identity, previous,
                    "source check policy must not isolate warm caches"
                );
            }
            previous_cache_identity = Some(target.cache_identity.clone());
        }
        Ok(())
    }

    #[test]
    fn release_owner_enters_unified_catalog_execution_with_schema_4_lock() -> eyre::Result<()> {
        let mut fixture = Fixture::new_for_target("1.19.2");
        let raw = crate::source_projection::core_release_project_role_fixtures::projected_test_lock(
            "1.19.2", 4,
        );
        fixture.set_project_file_for(
            "1.19.2",
            "sfm-toolchain.lock.json",
            "sfm-toolchain.lock.json",
            raw,
            false,
        )?;
        let key = Fixture::key(0, "release");
        fixture.publish(&key);
        let checked = fixture.collect(&key)?.check_current()?;
        let identity = prepare_catalog_identity(checked, NATIVE_DEPENDENCY_PROFILE)?;
        assert!(identity.is_catalog_release());
        assert_eq!(
            identity.catalog_target().unwrap().receipt.lockfile_sha256,
            crate::source_projection::provenance::sha256(raw)
        );
        Ok(())
    }
}
