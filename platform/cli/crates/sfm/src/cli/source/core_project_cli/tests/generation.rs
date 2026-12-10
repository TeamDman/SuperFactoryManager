use super::super::CoreProjectArgs;
use super::super::CoreProjectCommand;
use super::super::CoreProjectGradleArgs;
use super::super::CoreProjectSelectionArgs;
use super::super::core_project_report::project_report;
use super::super::generation_policy::GenerationPolicy;
use super::super::generation_validation_status::GenerationValidationStatus;
use super::super::invoke_gradle::invoke_gradle;
use super::fixture::fixture;
use super::fixture::invoke;
use crate::cli::InvocationHomes;
use eyre::Result;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_core::cancellation::CancellationToken;
use sfm_core::git_fixture;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_projection::catalog_project_metadata::CatalogProjectMetadata;
use sfm_projection::core_catalog::CoreCatalog;
use sfm_projection::core_inputs::CORE_ROOT;
use sfm_projection::core_inputs::authored_input_selector;
use sfm_projection::manifestation::render_selected;
use sfm_projection::sync::SyncMode;
use sfm_projection::verify_matrix::verify_selected;
use std::fs;
use std::path::Path;
use std::slice;

#[test]
fn batch_verification_matches_single_project_checks_and_detects_edit_on_next_invocation()
-> Result<()> {
    let (temp, mut args) = fixture();
    let root = temp.path();
    for key in ["released/nested", "ignored/nested"] {
        args.projection = key.into();
        invoke(&args, SyncMode::Apply, root)?;
    }
    let cancel = CancellationToken::new();
    let catalog = CoreCatalog::load(root, root)?;
    let keys = catalog.catalog.0.keys().cloned().collect::<Vec<_>>();
    let verify = || {
        let snapshot = CatalogProjectMetadata::load(CoreCatalog::load(root, root)?)?;
        verify_selected(&snapshot, &keys, 2, &cancel)
    };
    assert!(verify()?.values().all(Result::is_ok));
    let current = invoke(&args, SyncMode::Check, root)?;
    assert_eq!(current.unchanged.len(), current.artifacts.len());
    assert!(!current.writes_performed);
    let output = root
        .join(&current.project_dir)
        .join("src/main/java/Shared.java");
    let bytes = fs::read(&output)?;
    fs::remove_file(&output)?;
    drop(invoke(&args, SyncMode::Check, root).unwrap_err());
    verify()?[&args.projection].as_ref().unwrap_err();
    fs::write(output, bytes)?;
    fs::write(
        root.join(CORE_ROOT).join("src/main/java/Shared.java"),
        b"class Changed {}",
    )?;
    drop(invoke(&args, SyncMode::Check, root).unwrap_err());
    for result in verify()?.into_values() {
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("src/main/java/Shared.java")
        );
    }
    Ok(())
}

#[test]
fn named_dry_run_is_core_owned_and_does_not_write_or_claim_compilation() {
    let (temp, args) = fixture();
    let report = invoke(&args, SyncMode::DryRun, temp.path()).unwrap();
    assert!(!report.writes_performed);
    assert_eq!(report.compilation, GenerationValidationStatus::NotPerformed);
    assert_eq!(
        report.release_compatibility,
        GenerationValidationStatus::NotPerformed
    );
    assert_eq!(
        report.project_dir,
        "platform/minecraft/projections/released/nested"
    );
    assert!(
        report
            .artifacts
            .values()
            .all(|file| authored_input_selector(&file.authored_input).is_ok())
    );
    assert!(!temp.path().join(&report.project_dir).exists());
}

#[test]
fn root_template_omission_is_shared_by_manifest_sync_and_check() {
    let (temp, mut args) = fixture();
    args.projection = "ignored/nested".to_owned();
    let path = "Run-Optional.ps1";
    let core_file = temp.path().join(CORE_ROOT).join(path);
    let enabled = "{% project_file_if targets.forge %}\nWrite-Output 1\n";
    let disabled = "{% project_file_if targets.neoforge %}\nWrite-Output 1\n";
    fs::write(&core_file, enabled).unwrap();
    let first = invoke(&args, SyncMode::Apply, temp.path()).unwrap();
    let project = temp.path().join(first.project_dir);
    let output = project.join(path);
    assert_eq!(fs::read(&output).unwrap(), b"Write-Output 1\n");
    fs::write(project.join("notes.txt"), "keep").unwrap();
    fs::write(&core_file, disabled).unwrap();
    let (_repo, _inventory, selected) = render_selected(
        temp.path(),
        temp.path(),
        &[path.to_owned()],
        slice::from_ref(&args.projection),
        &CancellationToken::new(),
    )
    .unwrap();
    assert!(selected[0].artifacts.is_empty());
    assert!(selected[0].removed.contains(path));
    assert!(output.exists());
    let dry = invoke(&args, SyncMode::DryRun, temp.path()).unwrap();
    assert_eq!(dry.removed, [path]);
    assert!(!dry.writes_performed && output.exists());
    assert!(
        invoke(&args, SyncMode::Check, temp.path())
            .unwrap_err()
            .to_string()
            .contains(path)
    );
    let applied = invoke(&args, SyncMode::Apply, temp.path()).unwrap();
    assert_eq!(applied.removed, [path]);
    assert!(applied.writes_performed && !output.exists());
    invoke(&args, SyncMode::Check, temp.path()).unwrap();
    assert_eq!(fs::read(project.join("notes.txt")).unwrap(), b"keep");
    fs::write(core_file, enabled).unwrap();
    assert_eq!(
        invoke(&args, SyncMode::Apply, temp.path()).unwrap().created,
        [path]
    );
}

#[test]
fn exact_named_sync_check_and_contributor_hydration_preserve_edits() {
    let (temp, args) = fixture();
    let first = invoke(&args, SyncMode::Apply, temp.path()).unwrap();
    assert!(first.writes_performed);
    let project = temp.path().join(&first.project_dir);
    assert!(
        !project
            .join(".sfm-source-projection-manifest.json")
            .exists()
    );
    assert!(
        !invoke(&args, SyncMode::Check, temp.path())
            .unwrap()
            .writes_performed
    );
    let output = project.join("src/main/java/Shared.java");
    let replacement = b"// GENERATED by sfm-propagate-changes; edit the primary source or reconcile this file.\nclass Shared { int contributed; }\n";
    fs::write(&output, replacement).unwrap();
    drop(invoke(&args, SyncMode::Apply, temp.path()).unwrap_err());
    assert_eq!(fs::read(&output).unwrap(), replacement);
    fs::write(
        temp.path()
            .join(CORE_ROOT)
            .join("src/main/java/Shared.java"),
        b"class Shared { int contributed; }\n",
    )
    .unwrap();
    invoke(&args, SyncMode::Apply, temp.path()).unwrap();
    assert_eq!(fs::read(&output).unwrap(), replacement);
    invoke(&args, SyncMode::Check, temp.path()).unwrap();
}

#[test]
fn named_check_rejects_unowned_generated_source_like_native_compile() {
    let (temp, args) = fixture();
    let report = invoke(&args, SyncMode::Apply, temp.path()).unwrap();
    let extra = temp
        .path()
        .join(&report.project_dir)
        .join("src/main/java/Extra.java");
    fs::write(&extra, b"class Extra {}\n").unwrap();
    let error = CoreProjectArgs {
        command: CoreProjectCommand::Check(args),
    }
    .invoke_in(
        &CancellationToken::new(),
        temp.path(),
        &InvocationHomes::new(
            AppHome(temp.path().join("settings")),
            Ok(CacheHome(temp.path().join("cache"))),
        ),
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("missing or extra unowned source inputs"),
        "{error}"
    );
    assert_eq!(fs::read(extra).unwrap(), b"class Extra {}\n");
}

#[test]
fn ignored_development_and_trackable_release_destinations_do_not_collide() {
    let (temp, mut args) = fixture();
    let release = invoke(&args, SyncMode::Apply, temp.path()).unwrap();
    let release_manifest = fs::read(
        temp.path()
            .join(&release.project_dir)
            .join("src/main/java/Shared.java"),
    )
    .unwrap();
    args.projection = "ignored/nested".to_owned();
    let dev = invoke(&args, SyncMode::Apply, temp.path()).unwrap();
    assert_eq!(dev.environment, "dev");
    assert_eq!(
        fs::read(
            temp.path()
                .join(&release.project_dir)
                .join("src/main/java/Shared.java")
        )
        .unwrap(),
        release_manifest
    );
    git_fixture::stage_forced(
        temp.path(),
        Path::new("platform/minecraft/projections/ignored/nested/src/main/java/Shared.java"),
    );
    drop(invoke(&args, SyncMode::DryRun, temp.path()).unwrap_err());
}

#[test]
fn obsolete_manifests_and_missing_or_invalid_core_inputs_cannot_supply_fallbacks() {
    let (temp, args) = fixture();
    fs::write(
        temp.path()
            .join("platform/minecraft/source-projection.json"),
        b"not JSON",
    )
    .unwrap();
    invoke(&args, SyncMode::DryRun, temp.path()).unwrap();
    fs::write(
        temp.path().join(CORE_ROOT).join("build.gradle"),
        b"{% unknown %}",
    )
    .unwrap();
    drop(invoke(&args, SyncMode::DryRun, temp.path()).unwrap_err());
    assert!(
        !temp
            .path()
            .join("platform/minecraft/projections/released")
            .exists()
    );
}

#[test]
fn build_run_policy_never_implicitly_syncs_release_sources() {
    let (temp, mut args) = fixture();
    drop(
        project_report(
            &args,
            GenerationPolicy::BuildRun,
            "prepare",
            &None,
            &CancellationToken::new(),
            temp.path(),
        )
        .unwrap_err(),
    );
    assert!(
        !temp
            .path()
            .join("platform/minecraft/projections/released")
            .exists()
    );
    invoke(&args, SyncMode::Apply, temp.path()).unwrap();
    let release = project_report(
        &args,
        GenerationPolicy::BuildRun,
        "prepare",
        &None,
        &CancellationToken::new(),
        temp.path(),
    )
    .unwrap();
    assert!(!release.writes_performed);
    let before = fs::read(
        temp.path()
            .join(&release.project_dir)
            .join("src/main/java/Shared.java"),
    )
    .unwrap();
    args.projection = "ignored/nested".to_owned();
    let dev = project_report(
        &args,
        GenerationPolicy::BuildRun,
        "prepare",
        &None,
        &CancellationToken::new(),
        temp.path(),
    )
    .unwrap();
    assert!(dev.writes_performed);
    assert_eq!(
        fs::read(
            temp.path()
                .join(&release.project_dir)
                .join("src/main/java/Shared.java")
        )
        .unwrap(),
        before
    );
}

#[test]
fn invalid_task_or_profile_is_rejected_before_generation_or_jdk_acquisition() {
    for (task, profile) in [("jar --scan", None), ("jar", Some("unsafe profile"))] {
        let temp = tempfile::tempdir().unwrap();
        let args = CoreProjectGradleArgs {
            project: CoreProjectSelectionArgs {
                repo_root: Some(temp.path().to_path_buf()),
                projection: "anything".to_owned(),
            },
            java_home: None,
            task: Some(task.to_owned()),
            gradle_profile: profile.map(str::to_owned),
            offline: true,
        };
        let error = invoke_gradle(
            &MinecraftToolchainEnvironment::default(),
            args,
            false,
            &CancellationToken::new(),
            temp.path(),
            &CacheHome(temp.path().join("cache")),
        )
        .unwrap_err();
        assert!(error.to_string().contains("Gradle"));
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }
}

#[test]
fn sync_allow_dirty_respects_absent_scoped_and_bare_policies() -> Result<()> {
    let (temp, args) = fixture();
    let root = temp.path();
    let first = invoke(&args, SyncMode::Apply, root)?;
    let output_rel = format!("{}/src/main/java/Shared.java", first.project_dir);
    let output = root.join(&output_rel);
    let core_file = root.join(CORE_ROOT).join("src/main/java/Shared.java");

    // Leave the generated output uncommitted (dirty), then change the core template.
    fs::write(&core_file, b"class SharedV2 {}\n")?;
    let blocked = invoke(&args, SyncMode::Apply, root).unwrap_err();
    assert!(blocked.to_string().contains("--allow-dirty"));

    // A non-matching --allow-dirty path still refuses to overwrite.
    let wrong_scope = project_report(
        &args,
        GenerationPolicy::Requested(SyncMode::Apply),
        "sync",
        &Some(Some(
            "platform/minecraft/projections/other/file.java".to_owned(),
        )),
        &CancellationToken::new(),
        root,
    )
    .unwrap_err();
    assert!(wrong_scope.to_string().contains("--allow-dirty"));

    // A path-scoped --allow-dirty permits overwriting the matching dirty output.
    let scoped = project_report(
        &args,
        GenerationPolicy::Requested(SyncMode::Apply),
        "sync",
        &Some(Some(output_rel)),
        &CancellationToken::new(),
        root,
    )?;
    assert!(scoped.writes_performed);
    assert!(
        fs::read_to_string(&output)?.ends_with("class SharedV2 {}\n"),
        "expected updated generated output"
    );

    // Bare --allow-dirty permits overwriting any selected dirty output.
    fs::write(&core_file, b"class SharedV3 {}\n")?;
    let bare = project_report(
        &args,
        GenerationPolicy::Requested(SyncMode::Apply),
        "sync",
        &Some(None),
        &CancellationToken::new(),
        root,
    )?;
    assert!(bare.writes_performed);
    assert!(
        fs::read_to_string(&output)?.ends_with("class SharedV3 {}\n"),
        "expected updated generated output"
    );
    Ok(())
}
