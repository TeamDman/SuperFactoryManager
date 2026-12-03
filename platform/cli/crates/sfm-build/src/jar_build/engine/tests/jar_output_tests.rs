use super::fixtures::TestDir;
use super::fixtures::minimal_plan_for_paths;
use super::fixtures::test_build_request;
use super::fixtures::test_invocation;
use crate::branch_targets::BranchName;
use crate::cancellation::CancellationToken;
use crate::jar_build::ArtifactResolutionOptions;
use crate::jar_build::BuildRequest;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::JavaTrustConfig;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::Parallelism;
use crate::jar_build::engine;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::engine::BuildMode;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::engine::BuildProjectIdentity;
use crate::jar_build::engine::ChangedEntry;
use crate::jar_build::engine::DependencyPlan;
use crate::jar_build::engine::DependencySource;
use crate::jar_build::engine::ExecutionContext;
use crate::jar_build::engine::JarCompareReport;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::ManifestCompare;
use crate::jar_build::engine::TargetJarCompareReport;
use crate::jar_build::engine::add_loader_jarjar_entries;
use crate::jar_build::engine::normalize_manifest_bytes;
use crate::jar_build::engine::rust_output_jar_path;
use crate::jar_build::engine::should_package_project_entry;
use crate::jar_build::engine::write_compare_reports;
use crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
use crate::toolchain_lockfile_schema::version::v3::BundlePolicyV3;
use crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

#[test]
fn release_jar_excludes_dev_only_client_smoke_harness() {
    assert!(!should_package_project_entry(
        "ca/teamdman/sfm/client/handler/SFMClientSmokeRunHarness.class"
    ));
    assert!(should_package_project_entry(
        "ca/teamdman/sfm/client/handler/TitleScreenOpenTextEditorOnLaunchHandler.class"
    ));
}

#[test]
fn loader_jarjar_metadata_is_deterministic_for_forge_and_neogradle() {
    for kind in [
        LoaderToolchainKind::ForgeGradleForge,
        LoaderToolchainKind::NeoGradleUserdev,
    ] {
        let temp = tempfile::tempdir().expect("tempdir");
        let first = temp.path().join("zeta.jar");
        let second = temp.path().join("alpha.jar");
        fs::write(&first, b"zeta bytes").expect("fixture");
        fs::write(&second, b"alpha bytes").expect("fixture");
        let mut plan = minimal_plan_for_paths();
        plan.minecraft_dir = temp.path().join("minecraft");
        fs::create_dir_all(&plan.minecraft_dir).expect("minecraft dir");
        plan.loader_toolchain.kind = kind;
        plan.dependencies = vec![
            bundled_dependency("example:zeta:1.5.0", &first, "[1.0,2.0)", "1.5.0"),
            bundled_dependency("example:alpha:3.1.4", &second, "[3.1,4.0)", "3.1.4"),
        ];
        let context = ExecutionContext::new(&plan, CancellationToken::new()).expect("context");
        let mut entries = BTreeMap::new();
        add_loader_jarjar_entries(&context, &mut entries).expect("JarJar entries");
        assert_eq!(
            entries
                .get("META-INF/jarjar/alpha-3.1.4.jar")
                .expect("alpha nested bytes"),
            b"alpha bytes"
        );
        assert_eq!(
            entries
                .get("META-INF/jarjar/zeta-1.5.0.jar")
                .expect("zeta nested bytes"),
            b"zeta bytes"
        );
        let metadata_bytes = entries
            .get("META-INF/jarjar/metadata.json")
            .expect("metadata");
        let metadata_text = str::from_utf8(metadata_bytes).expect("metadata UTF-8");
        let metadata: engine::JarJarMetadata =
            facet_json::from_str(metadata_text).expect("metadata JSON");
        assert_eq!(metadata.jars[0].identifier.artifact, "alpha");
        assert_eq!(metadata.jars[0].version.range, "[3.1,4.0)");
        assert_eq!(metadata.jars[0].version.artifact_version, "3.1.4");
        assert!(!metadata.jars[0].is_obfuscated);
        assert_eq!(metadata.jars[1].identifier.artifact, "zeta");
    }
}

#[test]
fn loader_jarjar_rejects_duplicate_paths_and_policy_mismatch() {
    let temp = tempfile::tempdir().expect("tempdir");
    let one = temp.path().join("one.jar");
    let two = temp.path().join("two.jar");
    fs::write(&one, b"one").expect("fixture");
    fs::write(&two, b"two").expect("fixture");
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temp.path().join("minecraft");
    fs::create_dir_all(&plan.minecraft_dir).expect("minecraft dir");
    plan.dependencies = vec![
        bundled_dependency("one:shared:1.0", &one, "[1.0]", "1.0"),
        bundled_dependency("two:shared:1.0", &two, "[1.0]", "1.0"),
    ];
    let context = ExecutionContext::new(&plan, CancellationToken::new()).expect("context");
    let error = add_loader_jarjar_entries(&context, &mut BTreeMap::new())
        .expect_err("duplicate nested filename");
    assert!(error.to_string().contains("Duplicate JarJar"));

    plan.dependencies = vec![bundled_dependency("one:shared:1.0", &one, "[1.0]", "2.0")];
    let context = ExecutionContext::new(&plan, CancellationToken::new()).expect("context");
    let error = add_loader_jarjar_entries(&context, &mut BTreeMap::new())
        .expect_err("artifact version mismatch");
    assert!(error.to_string().contains("does not match"));
}

#[test]
fn loader_jarjar_omits_metadata_without_bundle_dependencies() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temp.path().join("minecraft");
    fs::create_dir_all(&plan.minecraft_dir).expect("minecraft dir");
    let context = ExecutionContext::new(&plan, CancellationToken::new()).expect("context");
    let mut entries = BTreeMap::new();
    add_loader_jarjar_entries(&context, &mut entries).expect("no bundle");
    assert!(!entries.contains_key("META-INF/jarjar/metadata.json"));
}

fn bundled_dependency(
    coordinate: &str,
    path: &Path,
    accepted_version_range: &str,
    artifact_version: &str,
) -> DependencyPlan {
    DependencyPlan {
        configuration: "jarJar".to_string(),
        bundle: Some(BundlePolicyV3 {
            accepted_version_range: accepted_version_range.to_string(),
            artifact_version: artifact_version.to_string(),
            is_obfuscated: false,
        }),
        artifact_treatment: ArtifactTreatmentV3::Plain,
        data_run_policy: DataRunPolicyV3::Exclude,
        notation: coordinate.to_string(),
        resolved_notation: coordinate.to_string(),
        source: DependencySource::Maven,
        cache_path: path.to_path_buf(),
        url: None,
        dynamic_version: false,
    }
}

#[test]
fn rust_output_jar_uses_rust_suffix() {
    let path = rust_output_jar_path(
        Path::new("platform/minecraft"),
        "Super Factory Manager (SFM)",
        "1.19.2",
        "4.33.0",
    );
    assert_eq!(
        path,
        Path::new(
            "platform/minecraft/build/libs/Super Factory Manager (SFM)-MC1.19.2-4.33.0-rust.jar"
        )
    );
}

#[test]
fn manifest_normalization_ignores_timestamp_by_default() {
    let left = b"Manifest-Version: 1.0\r\nImplementation-Timestamp: 2026-01-01T00:00:00-0400\r\nMixinConfigs: sfm.mixins.json\r\n";
    let right = b"Manifest-Version: 1.0\r\nImplementation-Timestamp: 2026-02-02T00:00:00-0400\r\nMixinConfigs: sfm.mixins.json\r\n";
    assert_eq!(
        normalize_manifest_bytes(left, false),
        normalize_manifest_bytes(right, false)
    );
    assert_ne!(
        normalize_manifest_bytes(left, true),
        normalize_manifest_bytes(right, true)
    );
}

#[test]
fn explicit_jar_paths_can_be_compared_without_flat_properties() -> eyre::Result<()> {
    let checkout = tempfile::tempdir()?;
    let gradle = checkout.path().join("gradle.jar");
    let rust = checkout.path().join("rust.jar");
    let paths = engine::resolve_compare_paths(checkout.path(), Some(&gradle), Some(&rust))?;
    assert_eq!(paths.gradle_jar, gradle);
    assert_eq!(paths.rust_jar, rust);
    Ok(())
}

#[test]
fn facet_json_serializes_compare_report() {
    let report = compare_report_fixture(false);
    let json = facet_json::to_string_pretty(&report).expect("report should serialize");
    assert!(json.contains("missing_entries"));
    assert!(json.contains("ignored_implementation_timestamp"));
}

#[test]
fn compare_report_json_preserves_single_shape_and_wraps_multi_target_reports() {
    let test_dir = TestDir::new("compare-report-json-shape");
    let single_path = test_dir.path.join("single.json");
    let multi_path = test_dir.path.join("multi.json");
    let first = TargetJarCompareReport {
        branch_name: BranchName::from("1.19.2"),
        worktree_path: PathBuf::from("D:/Repos/Minecraft/SFM/repos2/1.19.2"),
        report: compare_report_fixture(true),
    };
    let second = TargetJarCompareReport {
        branch_name: BranchName::from("1.20.1"),
        worktree_path: PathBuf::from("D:/Repos/Minecraft/SFM/repos2/1.20.1"),
        report: compare_report_fixture(false),
    };

    write_compare_reports(&[first], Some(&single_path)).expect("single report should write");
    let single_json = fs::read_to_string(&single_path).expect("single report should be readable");
    assert!(single_json.contains("\"gradle_jar\""));
    assert!(!single_json.contains("\"branch_name\""));

    write_compare_reports(&[second], Some(&multi_path)).expect("single report should rewrite");
    let single_again_json =
        fs::read_to_string(&multi_path).expect("rewritten single report should be readable");
    assert!(!single_again_json.contains("\"branch_name\""));

    let multi_reports = [
        TargetJarCompareReport {
            branch_name: BranchName::from("1.19.2"),
            worktree_path: PathBuf::from("D:/Repos/Minecraft/SFM/repos2/1.19.2"),
            report: compare_report_fixture(true),
        },
        TargetJarCompareReport {
            branch_name: BranchName::from("1.20.1"),
            worktree_path: PathBuf::from("D:/Repos/Minecraft/SFM/repos2/1.20.1"),
            report: compare_report_fixture(false),
        },
    ];
    write_compare_reports(&multi_reports, Some(&multi_path)).expect("multi report should write");
    let multi_json = fs::read_to_string(&multi_path).expect("multi report should be readable");
    assert!(multi_json.trim_start().starts_with('['));
    assert!(multi_json.contains("\"branch_name\""));
    assert!(multi_json.contains("\"1.20.1\""));
}

fn compare_report_fixture(matches: bool) -> JarCompareReport {
    JarCompareReport {
        gradle_jar: PathBuf::from("gradle.jar"),
        rust_jar: PathBuf::from("rust.jar"),
        strict_manifest: false,
        matches,
        total_gradle_entries: 1,
        total_rust_entries: 1,
        compared_entries: 1,
        missing_entries: if matches {
            Vec::new()
        } else {
            vec!["a.class".to_string()]
        },
        extra_entries: Vec::new(),
        changed_entries: if matches {
            Vec::new()
        } else {
            vec![ChangedEntry {
                path: "b.class".to_string(),
                gradle_hash: ContentHash::from_bytes(b"1", ContentHashAlgorithm::Blake3),
                rust_hash: ContentHash::from_bytes(b"2", ContentHashAlgorithm::Blake3),
            }]
        },
        manifest: ManifestCompare {
            compared: true,
            changed: false,
            ignored_implementation_timestamp: true,
            gradle_hash: Some(ContentHash::from_bytes(b"1", ContentHashAlgorithm::Blake3)),
            rust_hash: Some(ContentHash::from_bytes(b"1", ContentHashAlgorithm::Blake3)),
        },
    }
}

#[test]
fn fresh_jar_output_does_not_read_or_update_the_default_package_marker() -> eyre::Result<()> {
    let temporary = tempfile::tempdir()?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().to_path_buf();
    plan.cache_dir = temporary.path().join("build/sfm-toolchain");
    let default_output = temporary.path().join("default.jar");
    let alternate_output = temporary.path().join("alternate.jar");
    let marker = temporary.path().join("package.inputs.sha1");
    fs::write(&default_output, b"old default final")?;
    fs::write(&alternate_output, b"new alternate final")?;
    fs::write(&marker, b"old-default-inputs")?;
    plan.output_name = Some("alternate.jar".to_owned());
    plan.rust_output_jar = alternate_output;
    let previous_inputs = {
        let context = ExecutionContext::new(&plan, CancellationToken::new())?;
        assert!(!engine::package_cache_matches(
            &context,
            &marker,
            "old-default-inputs"
        )?);
        engine::write_package_cache_state(&context, &marker, "new-alternate-inputs")?;
        fs::read(&marker)?
    };
    assert_eq!(previous_inputs, b"old-default-inputs");
    plan.output_name = None;
    plan.rust_output_jar = default_output.clone();
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    assert!(engine::package_cache_matches(
        &context,
        &marker,
        "old-default-inputs"
    )?);
    assert!(!engine::package_cache_matches(
        &context,
        &marker,
        "new-alternate-inputs"
    )?);
    assert_eq!(fs::read(&default_output)?, b"old default final");
    Ok(())
}

#[test]
fn fresh_jar_output_writer_requires_its_exact_admitted_private_path() -> eyre::Result<()> {
    let temporary = tempfile::tempdir()?;
    let owner = dunce::canonicalize(temporary.path())?;
    fs::create_dir_all(owner.join("build/libs"))?;
    let cache_root = owner.join("build/cache");
    fs::create_dir_all(cache_root.join("project"))?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = owner.clone();
    plan.output_name = Some("fresh.jar".to_owned());
    plan.rust_output_jar = owner.join("build/libs/fresh.jar");
    drop(engine::project_package_writer_output(&plan, None).unwrap_err());
    let mut admitted =
        engine::fresh_jar_output::FreshJarOutput::prepare(&owner, &plan.rust_output_jar)?;
    drop(engine::project_package_writer_output(&plan, Some(&admitted)).unwrap_err());
    let private = admitted.private_output_directory(&cache_root)?;
    assert_eq!(
        engine::project_package_writer_output(&plan, Some(&admitted))?,
        private.path().join("reobfuscated.jar")
    );
    plan.cache_dir = cache_root.clone();
    let writer = admitted.private_output_path()?.to_path_buf();
    engine::require_named_package_writer_absent(&plan, &writer, Some(&admitted))?;
    fs::write(&writer, b"unexpected existing private output")?;
    assert!(engine::require_named_package_writer_absent(&plan, &writer, Some(&admitted)).is_err());
    plan.rust_output_jar = owner.join("build/libs/changed.jar");
    drop(engine::project_package_writer_output(&plan, Some(&admitted)).unwrap_err());
    // Release held private ancestry before the TempDir cleanup.
    drop(admitted);
    drop(private);
    Ok(())
}

#[test]
fn fresh_jar_output_worktree_selection_is_refused_before_planning() {
    let request = BuildRequest {
        project: test_build_request(Parallelism::Sequential),
        mode: BuildMode::Plan,
        output_name: Some("fresh.jar".to_owned()),
    };
    let error =
        engine::invoke_build(&request, &test_invocation(), &CancellationToken::new()).unwrap_err();
    assert!(
        error.to_string().contains("explicitly selected projection"),
        "{error:?}"
    );
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn fresh_jar_output_worktree_external_cache_is_refused_before_planning() -> eyre::Result<()> {
    let temporary = tempfile::tempdir()?;
    let root = dunce::canonicalize(temporary.path())?;
    let repository = root.join("repository");
    let project = repository.join("minecraft");
    let java = root.join("synthetic-sdk-not-executed");
    fs::create_dir_all(&project)?;
    fs::create_dir(&java)?;
    let external = root.join("owned-external-cache");
    let cancellation = CancellationToken::new();
    let derived = engine::native_cache_root::NativeCacheRoot::acquire(
        &external,
        &repository,
        &project,
        &java,
        &cancellation,
    )?;
    let marker = external.join(".sfm-native-cache-root.json");
    let before = fs::read(&marker)?;
    let planning = engine::NativePlanningOptions {
        host: MinecraftToolchainEnvironment::default(),
        java_trust: JavaTrustConfig::default(),
        cache_home: None,
        output_name: Some("fresh.jar".to_owned()),
        reuse_named_candidate: false,
        derived_cache_root: Some(derived),
        pinned_sdk: None,
        isolated_project_cache: None,
        mode: BuildMode::Plan,
        java_home: None,
        refresh: false,
        artifacts: ArtifactResolutionOptions::default(),
    };
    let identity = BuildProjectIdentity::Worktree {
        branch: BranchName::from("1.19.2"),
        root: repository.clone(),
    };
    let error = engine::create_plan_for_project(&planning, &identity, &cancellation).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Derived cache override requires an exact catalog-owned compile"),
        "{error:?}"
    );
    assert_eq!(fs::read(&marker)?, before);
    assert!(!external.join("projects").exists());
    assert!(!repository.join("platform/minecraft").exists());
    Ok(())
}
