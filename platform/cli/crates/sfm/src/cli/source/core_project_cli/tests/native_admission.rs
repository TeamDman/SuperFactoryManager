use super::super::CoreProjectCompileArgs;
use super::super::CoreProjectSelectionArgs;
use super::super::discover_source_repo_root;
use super::super::native_catalog_invocation::invoke_native_catalog;
use super::super::native_catalog_invocation::invoke_native_compile;
use super::super::native_catalog_invocation::invoke_native_jar;
use super::super::native_sdk_environment::NativeSdkEnvironment;
use super::super::native_sdk_selection::resolve_native_sdk_home;
use super::super::native_sdk_selection::select_native_sdk;
use super::fixture::fixture;
use crate::cli::InvocationHomes;
use eyre::Result;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::jar_build::engine::SdkAvailability;
use sfm_core::cancellation::CancellationToken;
use sfm_core::git_fixture;
use sfm_core::paths::AppHome;
use sfm_core::paths::CACHE_ROOT_MARKER;
use sfm_core::paths::CACHE_ROOT_MARKER_CONTENT;
use sfm_core::paths::CacheHome;
use sfm_projection::core_catalog::CoreCatalog;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

fn unavailable_cache_homes() -> InvocationHomes {
    InvocationHomes::new(
        AppHome(PathBuf::from("fixture-settings")),
        Err(eyre::eyre!("fixture cache unavailable")),
    )
}

#[test]
fn omitted_project_root_selects_only_a_valid_current_checkout() -> Result<()> {
    let (fixture, _) = fixture();
    let nested = fixture
        .path()
        .join("platform/minecraft/projections/ignored/nested");
    fs::create_dir_all(&nested)?;
    let mut project = CoreProjectSelectionArgs {
        repo_root: None,
        projection: "ignored/nested".to_owned(),
    };
    let unused_home = AppHome(fixture.path().join("unused-app-home"));
    project.resolve_root(&nested, &unused_home)?;
    let loaded = CoreCatalog::load(fixture.path(), &nested)?;
    assert_eq!(project.root()?, loaded.repo_root.as_path());

    let outside = tempfile::tempdir()?;
    let error = discover_source_repo_root(outside.path(), &unused_home).unwrap_err();
    assert!(error.to_string().contains("--repo-root"), "{error:?}");

    let other_git = tempfile::tempdir()?;
    git_fixture::init(other_git.path());
    let error = discover_source_repo_root(other_git.path(), &unused_home).unwrap_err();
    assert!(
        error.to_string().contains("not an SFM checkout"),
        "{error:?}"
    );
    Ok(())
}

#[test]
fn explicit_project_root_is_not_discovered_again() -> Result<()> {
    let (fixture, _) = fixture();
    let outside = tempfile::tempdir()?;
    let unused_home = AppHome(outside.path().join("unused-app-home"));
    let mut project = CoreProjectSelectionArgs {
        repo_root: Some(fixture.path().to_path_buf()),
        projection: "ignored/nested".to_owned(),
    };
    project.resolve_root(outside.path(), &unused_home)?;
    assert_eq!(project.root()?, fixture.path());
    Ok(())
}

#[test]
fn isolated_project_cache_rejects_unsafe_label_and_package_before_effects() {
    let mut args = CoreProjectCompileArgs {
        project: CoreProjectSelectionArgs {
            repo_root: Some(PathBuf::from("must-not-be-read")),
            projection: "unused".to_owned(),
        },
        dependency_profile: Some("rust-toolchain".to_owned()),
        java_home: Some(PathBuf::from("must-not-be-read")),
        cache_root: None,
        isolated_project_cache: Some("../escape".to_owned()),
        rebuild_shared_mcp: false,
        output_name: None,
        explain_rebuild: false,
        wait_for_build_lock: false,
    };
    let cancellation = CancellationToken::new();
    let invalid = invoke_native_catalog(
        &args,
        false,
        &cancellation,
        Path::new("."),
        &unavailable_cache_homes(),
    )
    .unwrap_err()
    .to_string();
    assert!(invalid.contains("ASCII label"), "{invalid}");
    args.isolated_project_cache = Some("pinned_rebuild_1".to_owned());
    let package = invoke_native_jar(
        &args,
        &cancellation,
        Path::new("."),
        &unavailable_cache_homes(),
    )
    .unwrap_err()
    .to_string();
    assert!(package.contains("compile-only"), "{package}");
    args.isolated_project_cache = None;
    args.rebuild_shared_mcp = true;
    let missing = invoke_native_catalog(
        &args,
        false,
        &cancellation,
        Path::new("."),
        &unavailable_cache_homes(),
    )
    .unwrap_err()
    .to_string();
    assert!(missing.contains("--isolated-project-cache"));
}

#[test]
fn alternate_named_jar_rejects_unsafe_or_unsupported_routes_before_effects() {
    let mut args = CoreProjectCompileArgs {
        project: CoreProjectSelectionArgs {
            repo_root: Some(PathBuf::from("must-not-be-read")),
            projection: "unused".to_owned(),
        },
        dependency_profile: None,
        java_home: Some(PathBuf::from("must-not-be-read")),
        cache_root: None,
        isolated_project_cache: None,
        rebuild_shared_mcp: false,
        output_name: Some("../escape.jar".to_owned()),
        explain_rebuild: false,
        wait_for_build_lock: false,
    };
    let cancellation = CancellationToken::new();
    let invalid = invoke_native_jar(
        &args,
        &cancellation,
        Path::new("."),
        &unavailable_cache_homes(),
    )
    .unwrap_err()
    .to_string();
    assert!(invalid.contains("fresh JAR name"), "{invalid}");

    args.output_name = Some("historical-check.jar".to_owned());
    let compile = invoke_native_compile(
        &args,
        &cancellation,
        Path::new("."),
        &unavailable_cache_homes(),
    )
    .unwrap_err()
    .to_string();
    assert!(compile.contains("only supported"), "{compile}");
}

#[test]
fn unknown_dependency_profile_is_rejected_before_effects() {
    let args = CoreProjectCompileArgs {
        project: CoreProjectSelectionArgs {
            repo_root: Some(PathBuf::from("must-not-be-read")),
            projection: "unused".to_owned(),
        },
        dependency_profile: Some("unsupported".to_owned()),
        java_home: Some(PathBuf::from("must-not-be-read")),
        cache_root: None,
        isolated_project_cache: None,
        rebuild_shared_mcp: false,
        output_name: None,
        explain_rebuild: false,
        wait_for_build_lock: false,
    };
    let cancellation = CancellationToken::new();
    for package in [false, true] {
        let result = if package {
            invoke_native_jar(
                &args,
                &cancellation,
                Path::new("."),
                &unavailable_cache_homes(),
            )
        } else {
            invoke_native_compile(
                &args,
                &cancellation,
                Path::new("."),
                &unavailable_cache_homes(),
            )
        };
        let error = result.unwrap_err().to_string();
        assert!(error.contains("rust-toolchain"), "{error}");
    }
}

#[test]
fn native_default_java_refuses_a_missing_project_lock_and_preserves_explicit_home() {
    let (temp, project) = fixture();
    let selected = CoreCatalog::load(project.root().unwrap(), temp.path()).unwrap();
    let mut args = CoreProjectCompileArgs {
        project,
        dependency_profile: None,
        java_home: None,
        cache_root: None,
        isolated_project_cache: None,
        rebuild_shared_mcp: false,
        output_name: None,
        explain_rebuild: false,
        wait_for_build_lock: false,
    };
    let error = resolve_native_sdk_home(
        &MinecraftToolchainEnvironment::default(),
        &args,
        &selected,
        17,
        SdkAvailability::InstallIfMissing,
        None,
        temp.path(),
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("synchronize its lock"), "{error}");
    let missing = select_native_sdk(
        NativeSdkEnvironment {
            host: &MinecraftToolchainEnvironment::default(),
            cache_home: None,
            invocation_dir: temp.path(),
        },
        &args,
        &selected,
        17,
        SdkAvailability::InstallIfMissing,
        &CancellationToken::new(),
    )
    .err()
    .expect("an absent generated lock cannot select a pinned SDK");
    assert!(missing.to_string().contains("sfm-toolchain.lock.json"));
    assert!(!selected.repo_root.join("sfm-toolchain-data").exists());

    let jdk = write_fixture_jdk(temp.path());
    args.java_home = Some(jdk.clone());
    assert!(
        resolve_native_sdk_home(
            &MinecraftToolchainEnvironment::default(),
            &args,
            &selected,
            17,
            SdkAvailability::InstallIfMissing,
            None,
            temp.path()
        )
        .unwrap()
        .ends_with("jdk")
    );
    let explicit = select_native_sdk(
        NativeSdkEnvironment {
            host: &MinecraftToolchainEnvironment::default(),
            cache_home: None,
            invocation_dir: temp.path(),
        },
        &args,
        &selected,
        17,
        SdkAvailability::InstallIfMissing,
        &CancellationToken::new(),
    )
    .unwrap();
    assert!(explicit.pinned.is_none());
    assert_eq!(
        dunce::simplified(&explicit.home),
        dunce::simplified(&dunce::canonicalize(jdk).unwrap())
    );
    assert_eq!(
        dunce::simplified(&explicit.cache_root),
        dunce::simplified(&selected.repo_root.join("sfm-toolchain-data"))
    );

    assert_configured_native_cache(temp.path(), &args, &selected);
}

fn assert_configured_native_cache(
    root: &Path,
    args: &CoreProjectCompileArgs,
    selected: &CoreCatalog,
) {
    let configured = dunce::canonicalize(root).unwrap().join("configured");
    fs::create_dir(&configured).unwrap();
    fs::write(
        configured.join(CACHE_ROOT_MARKER),
        CACHE_ROOT_MARKER_CONTENT,
    )
    .unwrap();
    let cache_home = CacheHome(configured.clone());
    let sdk = select_native_sdk(
        NativeSdkEnvironment {
            host: &MinecraftToolchainEnvironment::default(),
            cache_home: Some(&cache_home),
            invocation_dir: root,
        },
        args,
        selected,
        17,
        SdkAvailability::InstallIfMissing,
        &CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(sdk.cache_root, configured);
    assert!(!configured.join(".sfm-native-cache-root.json").exists());
}

fn write_fixture_jdk(root: &Path) -> PathBuf {
    let jdk = root.join("jdk");
    fs::create_dir_all(jdk.join("bin")).unwrap();
    fs::create_dir_all(jdk.join("lib")).unwrap();
    for relative in [
        if cfg!(windows) {
            "bin/java.exe"
        } else {
            "bin/java"
        },
        if cfg!(windows) {
            "bin/javac.exe"
        } else {
            "bin/javac"
        },
        "release",
        "lib/modules",
    ] {
        fs::write(jdk.join(relative), b"fixture").unwrap();
    }
    jdk
}
