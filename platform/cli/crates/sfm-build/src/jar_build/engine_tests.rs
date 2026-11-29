use super::ArtifactAuditIssueKind;
use super::clean_gametest_server_world;
use super::game_puppet_preview_source_identity;
use super::prepare_catalog_identity;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::java_mitigation::DISABLE_BASE64_INTRINSICS;
use crate::jar_build::java_mitigation::ENABLE_BASE64_INTRINSICS;
use crate::jar_build::java_mitigation::IGNORE_UNRECOGNIZED_VM_OPTIONS;
use crate::paths::AppHome;
use crate::paths::CacheHome;
use crate::source_cache::SourceCacheLayout;
use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
use crate::source_projection::core_inputs::CORE_ROOT;
use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;

#[test]
fn engine_run_junit_argfile_disables_base64_intrinsics_before_classpath() -> eyre::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("junit.java.args");
    super::write_junit_runner_argfile(
        &path,
        &["runner".into(), "console.jar".into()],
        dir.path(),
        dir.path(),
        &super::RunTestOptions::default(),
        Some(&MinecraftToolchainEnvironment::default()),
    )?;
    let contents = std::fs::read_to_string(&path)?;
    assert_eq!(
        contents.lines().take(3).collect::<Vec<_>>(),
        [IGNORE_UNRECOGNIZED_VM_OPTIONS, DISABLE_BASE64_INTRINSICS, "-cp"],
    );
    Ok(())
}

#[test]
fn engine_execute_argfile_mitigates_only_the_jvm_arguments() -> eyre::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("tool.java.args");
    let contents = super::write_java_tool_argument_file(
        &path,
        &["-Xmx512m"],
        "tool.jar",
        "example.Main",
        &[ENABLE_BASE64_INTRINSICS.to_owned(), "an argument".to_owned()],
        Some(&MinecraftToolchainEnvironment::default()),
    )?;
    assert_eq!(std::fs::read_to_string(&path)?, contents);
    assert_eq!(
        contents.lines().collect::<Vec<_>>(),
        [
            IGNORE_UNRECOGNIZED_VM_OPTIONS,
            DISABLE_BASE64_INTRINSICS,
            "-Xmx512m",
            "-cp",
            "tool.jar",
            "example.Main",
            ENABLE_BASE64_INTRINSICS,
            "\"an argument\"",
        ],
    );
    Ok(())
}

#[test]
fn legacy_dependency_remap_rejects_truncated_and_corrupt_cached_jars() -> eyre::Result<()> {
    let dir = tempfile::tempdir()?;
    let good = dir.path().join("good.jar");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&good)?);
    writer.start_file(
        "payload.bin",
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
    )?;
    std::io::Write::write_all(&mut writer, b"known-payload")?;
    writer.finish()?;
    super::verify_complete_dependency_jar(&good)?;

    let valid_bytes = std::fs::read(&good)?;
    let truncated = dir.path().join("truncated.jar");
    std::fs::write(&truncated, &valid_bytes[..20])?;
    assert!(super::verify_complete_dependency_jar(&truncated).is_err());
    assert_eq!(std::fs::read(&truncated)?, valid_bytes[..20]);

    let mut corrupt_bytes = valid_bytes.clone();
    let payload = b"known-payload";
    let offset = corrupt_bytes
        .windows(payload.len())
        .position(|window| window == payload)
        .ok_or_else(|| eyre::eyre!("test ZIP payload not found"))?;
    corrupt_bytes[offset] ^= 1;
    let corrupt = dir.path().join("corrupt.jar");
    std::fs::write(&corrupt, &corrupt_bytes)?;
    assert!(super::verify_complete_dependency_jar(&corrupt).is_err());
    assert_eq!(std::fs::read(&corrupt)?, corrupt_bytes);
    Ok(())
}

#[test]
fn legacy_dependency_remap_publishes_only_complete_successful_outputs() -> eyre::Result<()> {
    use super::PendingDependencyJar;
    use crate::cancellation::CancellationToken;
    use std::io::Write as _;

    let dir = tempfile::tempdir()?;
    let destination = dir.path().join("remapped.jar");
    let token = CancellationToken::new();
    let partial = |pending: &PendingDependencyJar<'_>| -> eyre::Result<()> {
        std::fs::write(pending.path(), b"PK partial")?;
        assert!(!destination.exists());
        Ok(())
    };
    let failed = PendingDependencyJar::produce(&destination, &token, |pending| {
        partial(pending)?;
        eyre::bail!("child failed after writing");
    });
    assert!(failed.is_err());
    assert!(PendingDependencyJar::produce(&destination, &token, partial).is_err());
    assert_eq!(std::fs::read_dir(dir.path())?.count(), 0);

    let write_valid = |pending: &PendingDependencyJar<'_>| -> eyre::Result<()> {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(pending.path())?);
        zip.start_file("example.class", zip::write::SimpleFileOptions::default())?;
        zip.write_all(b"example")?;
        zip.finish()?;
        Ok(())
    };
    let cancelled = CancellationToken::new();
    assert!(
        PendingDependencyJar::produce(&destination, &cancelled, |pending| {
            write_valid(pending)?;
            cancelled.request_cancel("after producer write");
            Ok(())
        })
        .is_err()
    );
    assert!(!destination.exists());

    PendingDependencyJar::produce(&destination, &token, write_valid)?;
    super::verify_complete_dependency_jar(&destination)?;
    let collision = dir.path().join("other.jar");
    assert!(
        PendingDependencyJar::produce(&collision, &token, |pending| {
            write_valid(pending)?;
            std::fs::write(&collision, b"existing invalid evidence")?;
            Ok(())
        })
        .is_err()
    );
    assert_eq!(std::fs::read(collision)?, b"existing invalid evidence");
    assert_eq!(std::fs::read_dir(dir.path())?.count(), 2);
    Ok(())
}

#[test]
fn java_tool_diagnostics_are_debug_only_but_runtime_logs_remain_info() {
    struct Capture(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Capture {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    for level in [tracing::Level::INFO, tracing::Level::DEBUG] {
        let bytes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let writer = std::sync::Arc::clone(&bytes);
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_max_level(level)
            .with_writer(move || Capture(std::sync::Arc::clone(&writer)))
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            super::trace_subprocess_line("java-tool", "decompiler", "stdout", "tool-trace-marker");
            super::trace_subprocess_line("minecraft", "client", "stdout", "runtime-info-marker");
        });
        let output = String::from_utf8(bytes.lock().unwrap().clone()).unwrap();
        assert!(output.contains("runtime-info-marker"));
        assert_eq!(
            output.contains("tool-trace-marker"),
            level == tracing::Level::DEBUG
        );
    }
}

#[cfg(windows)]
#[test]
fn development_java_launch_transports_long_cwd_but_retains_diagnostic_location() -> eyre::Result<()>
{
    let fixture = tempfile::tempdir()?;
    let mut diagnostic = fixture.path().to_path_buf();
    while diagnostic.as_os_str().len() < 273 {
        diagnostic.push("projection-cache-segment");
    }
    std::fs::create_dir_all(&diagnostic)?;
    let exe = std::env::current_exe()?;
    let original = std::process::Command::new(&exe)
        .args(["--list", "no_matching_regression_test"])
        .current_dir(super::java_tool_launch_cwd(&diagnostic, None)?)
        .output()
        .unwrap_err();
    assert_eq!(original.raw_os_error(), Some(267));
    let scratch = super::RetainedSpecialSourceScratch::create(&std::env::temp_dir())?;
    let cwd = super::java_tool_launch_cwd(&diagnostic, Some(&scratch))?;
    assert_ne!(cwd, diagnostic);
    assert!(cwd.as_os_str().len() < 240);
    assert!(
        std::process::Command::new(exe)
            .args(["--list", "no_matching_regression_test"])
            .current_dir(cwd)
            .output()?
            .status
            .success()
    );
    std::fs::write(scratch.path.join("unexpected.bin"), b"changed")?;
    assert!(super::java_tool_launch_cwd(&diagnostic, Some(&scratch)).is_err());
    assert!(diagnostic.is_dir());
    Ok(())
}

#[test]
fn java_tool_argument_file_transport_retains_exact_bytes_and_owned_lifetime() {
    let contents = b"-cp\n\"literal long classpath\"\nexample.Main\n";
    let transport = super::java_tool_argfile_transport(contents).unwrap();
    let path = transport.path().to_path_buf();
    assert_eq!(std::fs::read(&path).unwrap(), contents);
    let mut expected = std::ffi::OsString::from("@");
    expected.push(&path);
    assert_eq!(super::java_tool_argfile_argument(&path).unwrap(), expected);
    drop(transport);
    assert!(!path.exists());
}

#[test]
fn java_tool_argument_file_refuses_relative_transport_paths() {
    assert!(super::java_tool_argfile_argument(std::path::Path::new("java.args")).is_err());
}

#[cfg(windows)]
#[test]
fn java_tool_argument_file_refuses_long_and_verbatim_windows_transports() {
    let long = std::path::PathBuf::from("C:/").join("a".repeat(300));
    assert!(super::java_tool_argfile_argument(&long).is_err());
    assert!(
        super::java_tool_argfile_argument(std::path::Path::new(r"\\?\C:\short\java.args")).is_err()
    );
}

#[test]
fn live_launches_release_build_lock_after_snapshot_without_requiring_hotswap() {
    for kind in [
        RunKind::Client,
        RunKind::GameTestPreview,
        RunKind::Server,
        RunKind::ClientSmoke,
        RunKind::GameTestServer,
        RunKind::Data,
    ] {
        assert!(super::releases_build_cache_lock_before_launch(
            kind,
            &RunOptions::default()
        ));
    }
    assert!(!super::releases_build_cache_lock_before_launch(
        RunKind::Test,
        &RunOptions::default()
    ));
}

#[test]
fn java_cache_identity_changes_with_verified_archive_digest() {
    let mut java = JavaPlan {
        executable: std::path::PathBuf::from("jdk/bin/java"),
        home: Some(std::path::PathBuf::from("jdk")),
        version_output: "openjdk version \"17.0.14\"".to_owned(),
        major_version: 17,
        selection: "lockfile-pin".to_owned(),
        pin_url: Some("https://example.invalid/jbrsdk.zip".to_owned()),
        pin_sha512: Some("a".repeat(128)),
        pin_spec_identity: None,
        execution_identity: None,
        java_trust_sha256: None,
    };
    let first = java.cache_identity();
    java.home = Some(std::path::PathBuf::from("another-jdk-cache-home"));
    assert_eq!(first, java.cache_identity());
    java.pin_sha512 = Some("b".repeat(128));
    assert_ne!(first, java.cache_identity());
    java.pin_sha512 = None;
    assert_ne!(first, java.cache_identity());
    java.selection = "legacy-discovery".to_owned();
    assert_eq!(java.cache_identity(), java.version_output);
    let default_trust = java.cache_identity();
    java.java_trust_sha256 = Some("sha256:a".to_owned());
    assert_ne!(java.cache_identity(), default_trust);
    java.execution_identity = Some("held-sdk".to_owned());
    let first_store = java.cache_identity();
    java.java_trust_sha256 = Some("sha256:b".to_owned());
    assert_ne!(java.cache_identity(), first_store);
}
use super::ArtifactAuditOptions;
use super::ArtifactAuditSeverity;
use super::ArtifactId;
use super::ArtifactLockEntry;
use super::ArtifactLockfile;
use super::ArtifactPlan;
use super::ArtifactPortabilityAudit;
use super::ArtifactProvenance;
use super::ArtifactPurpose;
use super::ArtifactSource;
use super::BuildMode;
use super::BuildOptions;
use super::BuildPlan;
use super::BuildProjectIdentity;
use super::ChangedEntry;
use super::DependencyLockEntry;
use super::DependencyPlan;
use super::DependencySource;
use super::ExecutionContext;
use super::ForgeUserdevConfig;
use super::GraphNode;
use super::JarCompareReport;
use super::JavaPlan;
use super::LoaderToolchainKind;
use super::LoaderToolchainPlan;
use super::ManifestCompare;
use super::MavenCoordinate;
use super::McpConfigJson;
use super::McpConfigPlan;
use super::MinecraftPlan;
use super::MinecraftVersionJson;
use super::MojangVersionManifest;
use super::NodeStatus;
use super::ParchmentData;
use super::Repository;
use super::Resolver;
use super::RunKind;
use super::RunOptions;
use super::SourceBuildProvenance;
use super::SourceBuildSystem;
use super::TargetJarCompareReport;
use super::acquire_build_cache_lock;
use super::add_loader_jarjar_entries;
use super::apply_client_automation_timing_properties;
use super::apply_client_projection_key_property;
use super::apply_client_title_screen_property;
use super::apply_game_puppet_filter_property;
use super::apply_game_puppet_game_test_property;
use super::apply_game_test_filter_property;
use super::artifact_lock_path;
use super::artifact_portability_audit;
use super::audit_artifact_lockfile;
use super::audit_artifacts_for_target;
use super::build_artifact_lockfile;
use super::build_cache_lock_path;
use super::cargo_source_build_target_dir;
use super::compare_version_text;
use super::copy_file_to_path_checked;
use super::dependency_selected_for_run;
use super::diagnostic_counts_from_log_text;
use super::download_to_path_overwrite_with_expected_hash;
use super::enforce_portable_artifacts;
use super::execute_targets_parallel;
use super::execute_targets_parallel_with_cancellation;
use super::extract_client_puppet_failure;
use super::extract_client_puppet_pass_count;
use super::extract_failed_gametest_names;
use super::extract_sfm_game_test_names;
use super::game_puppet_launch_timeout;
use super::is_api_classifier;
use super::is_excluded_source;
use super::minecraft_library_jars_from_version_json;
use super::normalize_manifest_bytes;
use super::parchment_coordinate;
use super::parse_maven_versions;
use super::partition_game_test_candidates;
use super::portable_cache_path;
use super::prepare_client_automation_options;
use super::prepare_existing_artifact_for_reuse;
use super::preview_program_args;
use super::preview_runtime_owns_capture_options;
use super::project_v3_artifact_lockfile;
use super::read_optional_artifact_lockfile;
use super::refresh_maintained_lockfile_document;
use super::replace_artifact_file;
use super::resolve_loader_toolchain;
use super::run_dependency_configurations;
use super::run_max_launch_attempts;
use super::rust_output_jar_path;
use super::set_minecraft_option;
use super::should_include_plain_run_dependencies;
use super::should_include_project_run_dependencies;
use super::should_keep_split_minecraft_runtime_entry;
use super::should_package_project_entry;
use super::source_build_provenance;
use super::source_git_provenance;
use super::validate_game_puppet_completion;
use super::write_compare_reports;
use super::write_unique_temp_file;
use crate::artifact_lock::ArtifactLock;
use crate::branch_targets::BranchName;
use crate::branch_targets::BranchQuery;
use crate::branch_targets::MinecraftVersion;
use crate::branch_targets::WorktreePath;
use crate::branch_targets::WorktreeTarget;
use crate::cancellation::CancellationToken;
use crate::jar_build::ClientPuppetKeepOpen;
use crate::jar_build::ClientTitleScreen;
use crate::jar_build::ErrorAction;
use crate::jar_build::GamePuppetKeepOpen;
use crate::jar_build::Parallelism;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::hash::ContentHashAlgorithm;
use reqwest::blocking::Client;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering as AtomicOrdering;
use std::thread;
use std::time::Duration;
use std::time::Instant;

fn legacy_sha1_hash(input: &str) -> ContentHash {
    ContentHash::parse_hex(input, ContentHashAlgorithm::Sha1).expect("test SHA-1 should parse")
}

#[test]
fn parses_classifier_coordinate() {
    let coordinate = MavenCoordinate::parse("net.minecraftforge:forge:1.19.2-43.4.0:userdev")
        .expect("coordinate should parse");
    assert_eq!(
        coordinate.to_string(),
        "net.minecraftforge:forge:1.19.2-43.4.0:userdev"
    );
    assert_eq!(coordinate.file_name(), "forge-1.19.2-43.4.0-userdev.jar");
}

#[test]
fn parses_zip_coordinate() {
    let coordinate =
        MavenCoordinate::parse("de.oceanlabs.mcp:mcp_config:1.19.2-20220805.130853@zip")
            .expect("coordinate should parse");
    assert_eq!(
        coordinate.file_name(),
        "mcp_config-1.19.2-20220805.130853.zip"
    );
}

#[test]
fn extracts_client_puppet_pass_and_failure_markers() {
    assert_eq!(
        extract_client_puppet_pass_count(
            "[Render thread/INFO]: SFM_CLIENT_PUPPET_TESTS_PASSED required=206 total=206"
        ),
        Some(206)
    );

    let failure = extract_client_puppet_failure(
        "[Render thread/INFO]: SFM_CLIENT_PUPPET_TESTS_FAILED required_failed=7 optional_failed=1 required=190 total=191",
    )
    .expect("failure marker should parse");

    assert_eq!(failure.required_failed, 7);
    assert_eq!(failure.optional_failed, 1);
    assert_eq!(failure.required_count, 190);
    assert_eq!(failure.total_count, 191);
}

#[test]
fn parses_parchment_date_first_and_mc_first_versions() {
    assert_eq!(
        parchment_coordinate("2022.11.27-1.19.2")
            .expect("date-first parchment coordinate should parse")
            .to_string(),
        "org.parchmentmc.data:parchment-1.19.2:2022.11.27@zip"
    );
    assert_eq!(
        parchment_coordinate("1.19.3-2023.03.12-1.19.4")
            .expect("mc-first parchment coordinate should parse")
            .to_string(),
        "org.parchmentmc.data:parchment-1.19.3:2023.03.12@zip"
    );
}

#[test]
fn set_minecraft_option_replaces_or_appends_option() {
    let existing = "version:3700\nonboardAccessibility:true\nnarrator:0\n";
    assert_eq!(
        set_minecraft_option(existing, "onboardAccessibility", "false"),
        "version:3700\nonboardAccessibility:false\nnarrator:0\n"
    );
    assert_eq!(
        set_minecraft_option("version:3700\n", "onboardAccessibility", "false"),
        "version:3700\nonboardAccessibility:false\n"
    );
    assert_eq!(
        set_minecraft_option("pauseOnLostFocus:true\n", "pauseOnLostFocus", "false"),
        "pauseOnLostFocus:false\n"
    );
}

#[test]
fn client_automation_options_disable_onboarding_and_focus_pause() {
    let test_dir = tempfile::Builder::new()
        .prefix("sfm-client-options-")
        .tempdir()
        .expect("test temp dir should be created");
    let minecraft_dir = test_dir.path().join("minecraft");
    let puppet_dir = minecraft_dir.join("runClientPuppet");
    fs::create_dir_all(&puppet_dir).expect("create puppet run dir");
    let options_path = puppet_dir.join("options.txt");
    fs::write(
        &options_path,
        "version:3955\nonboardAccessibility:true\npauseOnLostFocus:true\n",
    )
    .expect("write existing options");

    let prepared = prepare_client_automation_options(
        &minecraft_dir,
        &puppet_dir,
        RunKind::ClientPuppet,
        &RunOptions::default(),
        false,
    )
    .expect("prepare client puppet options");

    assert_eq!(prepared, Some(options_path.clone()));
    let updated = fs::read_to_string(&options_path).expect("read updated options");
    assert!(updated.contains("onboardAccessibility:false\n"));
    assert!(updated.contains("narrator:0\n"));
    assert!(updated.contains("pauseOnLostFocus:false\n"));
    assert!(updated.contains("enableVsync:false\n"));
    assert!(updated.contains("maxFps:260\n"));
    assert!(updated.contains("tutorialStep:none\n"));

    let client_dir = minecraft_dir.join("runClient");
    fs::create_dir_all(&client_dir).expect("create client run dir");
    let untouched = prepare_client_automation_options(
        &minecraft_dir,
        &client_dir,
        RunKind::Client,
        &RunOptions::default(),
        false,
    )
    .expect("skip regular client options");
    assert_eq!(untouched, None);
    assert!(!client_dir.join("options.txt").exists());
}

#[test]
fn game_puppet_options_set_the_requested_master_volume() {
    let test_dir = tempfile::Builder::new()
        .prefix("sfm-game-puppet-options-")
        .tempdir()
        .expect("test temp dir should be created");
    let minecraft_dir = test_dir.path().join("minecraft");
    let puppet_dir = minecraft_dir.join("runGameTestPreview");
    fs::create_dir_all(&puppet_dir).expect("create puppet run dir");
    let options_path = puppet_dir.join("options.txt");
    fs::write(&options_path, "soundCategory_master:0.25\n").expect("write existing options");

    prepare_client_automation_options(
        &minecraft_dir,
        &puppet_dir,
        RunKind::GameTestPreview,
        &RunOptions {
            game_puppet_mute: true,
            ..RunOptions::default()
        },
        false,
    )
    .expect("prepare muted puppet options");
    let muted = fs::read_to_string(&options_path).expect("read muted options");
    assert!(muted.contains("soundCategory_master:0.0\n"));

    prepare_client_automation_options(
        &minecraft_dir,
        &puppet_dir,
        RunKind::GameTestPreview,
        &RunOptions {
            game_puppet_mute: false,
            ..RunOptions::default()
        },
        false,
    )
    .expect("prepare unmuted puppet options");
    let unmuted = fs::read_to_string(&options_path).expect("read unmuted options");
    assert!(unmuted.contains("soundCategory_master:1.0\n"));
}

#[test]
fn preview_runtime_option_ownership_requires_the_exact_selected_development_lease() {
    assert!(preview_runtime_owns_capture_options(
        RunKind::GameTestPreview,
        "1.19.2",
        true,
        true,
    ));
    assert!(preview_runtime_owns_capture_options(
        RunKind::GameTestPreview,
        "1.21.1",
        true,
        true,
    ));
    for (kind, version, development, selected_lease) in [
        (RunKind::GameTestPreview, "1.19.2", false, true),
        (RunKind::GameTestPreview, "1.19.4", true, true),
        (RunKind::GameTestPreview, "1.19.2", true, false),
        (RunKind::GameTestPreview, "1.21.1", true, false),
        (RunKind::GameTestPreview, "1.21.1", false, true),
        (RunKind::ClientSmoke, "1.19.2", true, true),
        (RunKind::ClientPuppet, "1.19.2", true, true),
        (RunKind::Client, "1.19.2", true, true),
        (RunKind::GameTestServer, "1.19.2", true, true),
    ] {
        assert!(
            !preview_runtime_owns_capture_options(kind, version, development, selected_lease),
            "{kind:?} {version} development={development} selected_lease={selected_lease}"
        );
    }
}

#[test]
fn preview_runtime_lease_preserves_capture_options_and_legacy_runs_keep_overrides() {
    let test_dir = tempfile::tempdir().expect("create options fixture");
    let minecraft_dir = test_dir.path().join("minecraft");
    for (index, (kind, runtime_owns_options, preserve)) in [
        (RunKind::GameTestPreview, true, true),
        (RunKind::GameTestPreview, false, false),
        (RunKind::ClientSmoke, true, false),
        (RunKind::ClientPuppet, true, false),
    ]
    .into_iter()
    .enumerate()
    {
        let working_dir = minecraft_dir.join(format!("run-{index}"));
        fs::create_dir_all(&working_dir).expect("create options run dir");
        let options = working_dir.join("options.txt");
        fs::write(
            &options,
            "version:3955\npauseOnLostFocus:true\nenableVsync:true\nmaxFps:73\nunrelated:keep-me\nsoundCategory_master:0.25\n",
        )
        .expect("write inherited options");
        assert_eq!(
            prepare_client_automation_options(
                &minecraft_dir,
                &working_dir,
                kind,
                &RunOptions {
                    game_puppet_mute: true,
                    ..RunOptions::default()
                },
                runtime_owns_options,
            )
            .expect("prepare client options"),
            Some(options.clone())
        );
        let updated = fs::read_to_string(&options).expect("read prepared options");
        for (key, value) in if preserve {
            [
                ("pauseOnLostFocus", "true"),
                ("enableVsync", "true"),
                ("maxFps", "73"),
            ]
        } else {
            [
                ("pauseOnLostFocus", "false"),
                ("enableVsync", "false"),
                ("maxFps", "260"),
            ]
        } {
            let expected = format!("{key}:{value}");
            assert!(updated.lines().any(|line| line == expected));
        }
        assert!(updated.contains("unrelated:keep-me\n"));
        assert!(updated.contains("onboardAccessibility:false\n"));
        assert!(updated.contains("narrator:0\n"));
        assert!(updated.contains("tutorialStep:none\n"));
        if matches!(kind, RunKind::GameTestPreview) {
            assert!(updated.contains("soundCategory_master:0.0\n"));
        } else {
            assert!(updated.contains("soundCategory_master:0.25\n"));
        }
    }
}

#[test]
fn preview_runtime_lease_does_not_seed_absent_capture_options() {
    let test_dir = tempfile::tempdir().expect("create options fixture");
    let minecraft_dir = test_dir.path().join("minecraft");
    let working_dir = minecraft_dir.join("runGameTestPreview");
    fs::create_dir_all(&working_dir).expect("create preview run dir");
    let options = working_dir.join("options.txt");
    fs::write(&options, "unrelated:keep-me\n").expect("write inherited options");
    prepare_client_automation_options(
        &minecraft_dir,
        &working_dir,
        RunKind::GameTestPreview,
        &RunOptions::default(),
        true,
    )
    .expect("prepare leased preview options");
    let updated = fs::read_to_string(&options).expect("read preview options");
    for key in ["pauseOnLostFocus", "enableVsync", "maxFps"] {
        let prefix = format!("{key}:");
        assert!(!updated.lines().any(|line| line.starts_with(&prefix)));
    }
    assert!(updated.contains("unrelated:keep-me\n"));
}

#[test]
fn build_cache_lock_acquires_when_uncontended() {
    let test_dir = tempfile::Builder::new()
        .prefix("sfm-build-cache-lock-")
        .tempdir()
        .expect("test temp dir should be created");
    let mut plan = minimal_plan_for_paths();
    plan.cache_dir = test_dir.path().join("sfm-toolchain");
    let options = test_build_options(Parallelism::Sequential);

    let lock = acquire_build_cache_lock(&options, &plan, "test build")
        .expect("uncontended build cache lock should acquire");

    assert_eq!(lock.path(), build_cache_lock_path(&plan).as_path());
    assert!(build_cache_lock_path(&plan).is_file());
    drop(lock);
}

#[test]
fn build_cache_lock_fails_fast_when_contended() {
    let test_dir = tempfile::Builder::new()
        .prefix("sfm-build-cache-lock-contended-")
        .tempdir()
        .expect("test temp dir should be created");
    let mut plan = minimal_plan_for_paths();
    plan.cache_dir = test_dir.path().join("sfm-toolchain");
    let options = test_build_options(Parallelism::Sequential);
    let held_lock =
        ArtifactLock::acquire(build_cache_lock_path(&plan), "held build cache").expect("held lock");

    let error = acquire_build_cache_lock(&options, &plan, "test build")
        .expect_err("contended build cache lock should fail fast");
    let message = error.to_string();

    assert!(message.contains("SFM build cache for branch 1.19.2 is already locked"));
    assert!(message.contains("--wait-for-build-lock"));
    drop(held_lock);
}

#[test]
fn build_cache_lock_waits_when_requested() {
    let test_dir = tempfile::Builder::new()
        .prefix("sfm-build-cache-lock-wait-")
        .tempdir()
        .expect("test temp dir should be created");
    let mut plan = minimal_plan_for_paths();
    plan.cache_dir = test_dir.path().join("sfm-toolchain");
    let mut options = test_build_options(Parallelism::Sequential);
    options.wait_for_build_lock = true;
    let held_lock =
        ArtifactLock::acquire(build_cache_lock_path(&plan), "held build cache").expect("held lock");
    let release_thread = thread::spawn(move || {
        thread::sleep(Duration::from_millis(40));
        drop(held_lock);
    });

    let started = Instant::now();
    let lock = acquire_build_cache_lock(&options, &plan, "test build")
        .expect("wait mode should acquire after held lock drops");

    assert!(started.elapsed() >= Duration::from_millis(30));
    drop(lock);
    release_thread.join().expect("release thread should finish");
}

#[test]
fn game_test_run_filter_sets_selection_property_for_game_test_runners() {
    let run_options = RunOptions {
        game_test_filter: Some(" wither_aggro_* ".to_string()),
        game_test_bisect: None,
        ..RunOptions::default()
    };
    let mut server_properties = BTreeMap::new();
    apply_game_test_filter_property(
        &mut server_properties,
        RunKind::GameTestServer,
        &run_options,
    );
    assert_eq!(
        server_properties
            .get("sfm.gametestSelection")
            .map(String::as_str),
        Some("wither_aggro_*")
    );

    let mut puppet_properties = BTreeMap::new();
    apply_game_test_filter_property(&mut puppet_properties, RunKind::ClientPuppet, &run_options);
    assert_eq!(
        puppet_properties
            .get("sfm.gametestSelection")
            .map(String::as_str),
        Some("wither_aggro_*")
    );

    let mut client_properties = BTreeMap::new();
    apply_game_test_filter_property(&mut client_properties, RunKind::Client, &run_options);
    assert!(!client_properties.contains_key("sfm.gametestSelection"));

    let mut blank_properties = BTreeMap::new();
    apply_game_test_filter_property(
        &mut blank_properties,
        RunKind::GameTestServer,
        &RunOptions {
            game_test_filter: Some("  ".to_string()),
            game_test_bisect: None,
            ..RunOptions::default()
        },
    );
    assert!(!blank_properties.contains_key("sfm.gametestSelection"));
}

#[test]
fn private_gametest_serializes_mod_construction_only_on_1_20_1() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let session = temp.path().join("launches/session-test");
    let run = session.join("runGameTest");
    std::fs::create_dir_all(&run)?;
    let fml_config = run.join("config/fml.toml");
    super::prepare_gametest_loader_config(&session, &run, "1.20.2")?;
    assert!(!fml_config.exists());
    super::prepare_gametest_loader_config(&session, &run, "1.20.1")?;
    assert_eq!(std::fs::read(fml_config)?, b"maxThreads = 1\n");
    Ok(())
}

#[test]
fn headless_game_test_world_is_private_flat_and_preserves_slot_world() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let slot = temp.path().join("slots/1");
    let old_world = slot.join("runGameTest/world");
    std::fs::create_dir_all(&old_world)?;
    std::fs::write(old_world.join("level.dat"), b"existing world")?;
    let old_game_test_world = slot.join("runGameTest/gametestserver");
    std::fs::create_dir(&old_game_test_world)?;
    std::fs::write(
        old_game_test_world.join("level.dat"),
        b"existing test world",
    )?;
    let session = slot.join("launches/session-test");
    let private_run = session.join("runGameTest");
    std::fs::create_dir_all(&private_run)?;

    clean_gametest_server_world(&session, &private_run)?;
    assert_eq!(
        std::fs::read(private_run.join("server.properties"))?,
        b"level-name=gametestserver\nlevel-type=minecraft\\:flat\n"
    );
    assert_eq!(
        std::fs::read(old_world.join("level.dat"))?,
        b"existing world"
    );
    assert_eq!(
        std::fs::read(old_game_test_world.join("level.dat"))?,
        b"existing test world"
    );

    let private_world = private_run.join("gametestserver");
    std::fs::create_dir(&private_world)?;
    std::fs::write(private_world.join("level.dat"), b"new test world")?;
    clean_gametest_server_world(&session, &private_run)?;
    assert!(!private_world.exists());
    assert_eq!(
        std::fs::read(old_world.join("level.dat"))?,
        b"existing world"
    );
    assert_eq!(
        std::fs::read(old_game_test_world.join("level.dat"))?,
        b"existing test world"
    );
    assert!(clean_gametest_server_world(&session, &slot.join("runGameTest")).is_err());
    Ok(())
}

#[test]
fn game_puppet_preview_uses_its_own_selection_property_and_viewport() {
    let run_options = RunOptions {
        game_puppet_filter: Some(" move_1_stack_direct_walkthrough ".to_string()),
        game_puppet_game_test: Some(" move_1_stack_direct ".to_string()),
        preview_width: 1600,
        preview_height: 900,
        ..RunOptions::default()
    };
    let mut preview_properties = BTreeMap::new();
    apply_game_puppet_filter_property(
        &mut preview_properties,
        RunKind::GameTestPreview,
        &run_options,
    );
    assert_eq!(
        preview_properties
            .get("sfm.gamePuppetSelection")
            .map(String::as_str),
        Some("move_1_stack_direct_walkthrough")
    );
    apply_game_puppet_game_test_property(
        &mut preview_properties,
        RunKind::GameTestPreview,
        &run_options,
    );
    assert_eq!(
        preview_properties
            .get("sfm.gamePuppet.gameTest")
            .map(String::as_str),
        Some("move_1_stack_direct")
    );
    assert_eq!(
        preview_program_args(RunKind::GameTestPreview, &run_options),
        vec![
            "--width".to_string(),
            "1600".to_string(),
            "--height".to_string(),
            "900".to_string(),
        ]
    );

    let mut client_puppet_properties = BTreeMap::new();
    apply_game_puppet_filter_property(
        &mut client_puppet_properties,
        RunKind::ClientPuppet,
        &run_options,
    );
    assert!(!client_puppet_properties.contains_key("sfm.gamePuppetSelection"));
    apply_game_puppet_game_test_property(
        &mut client_puppet_properties,
        RunKind::ClientPuppet,
        &run_options,
    );
    assert!(!client_puppet_properties.contains_key("sfm.gamePuppet.gameTest"));
    assert!(preview_program_args(RunKind::ClientPuppet, &run_options).is_empty());
}

#[test]
fn game_puppet_completion_requires_an_explicit_success_marker() {
    let launch_log = Path::new("preview-launch.log");
    validate_game_puppet_completion(
        "SFM_GAME_PUPPET_COMPLETE failed=0 total=1\nSFM_GAME_PUPPET_VIEWPORT_RESTORED actual_width=1280 actual_height=720",
        launch_log,
        GamePuppetKeepOpen::None,
    )
    .unwrap();
    assert!(validate_game_puppet_completion(
        "SFM_GAME_PUPPET_FAILED puppet=example action=capture error=timeout\nSFM_GAME_PUPPET_COMPLETE failed=1 total=1",
        launch_log,
        GamePuppetKeepOpen::None,
    )
    .is_err());
    assert!(
        validate_game_puppet_completion(
            "ordinary client exit",
            launch_log,
            GamePuppetKeepOpen::None
        )
        .is_err()
    );
}

#[test]
fn game_puppet_hold_requires_complete_assertions_and_matching_explicit_viewport_evidence() {
    let launch_log = Path::new("held-preview.log");
    let complete = "SFM_GAME_PUPPET_COMPLETE failed=0 total=2";
    let viewport = "SFM_GAME_PUPPET_VIEWPORT_RETAINED keep_open_seconds=-1 variant=1920x1080@3 actual_width=1920 actual_height=1080 framebuffer_width=1920 framebuffer_height=1080 requested_gui_scale=3 effective_gui_scale=3 logical_width=640 logical_height=360";
    let held = format!(
        "SFM_GAME_PUPPET_SUCCEEDED puppet=last\n{complete}\n{viewport}\nSFM_GAME_PUPPET_KEEP_FINAL_WORLD_OPEN"
    );
    validate_game_puppet_completion(&held, launch_log, GamePuppetKeepOpen::Forever).unwrap();
    assert!(validate_game_puppet_completion(&held, launch_log, GamePuppetKeepOpen::None).is_err());
    assert!(
        validate_game_puppet_completion(
            &held,
            launch_log,
            GamePuppetKeepOpen::Countdown { seconds: 5 }
        )
        .is_err()
    );
    let countdown = held.replace("keep_open_seconds=-1", "keep_open_seconds=5");
    validate_game_puppet_completion(
        &countdown,
        launch_log,
        GamePuppetKeepOpen::Countdown { seconds: 5 },
    )
    .unwrap();
    validate_game_puppet_completion(
        &format!(
            "{countdown}\nSFM_GAME_PUPPET_VIEWPORT_RESTORED actual_width=1280 actual_height=720"
        ),
        launch_log,
        GamePuppetKeepOpen::Countdown { seconds: 5 },
    )
    .unwrap();
    for invalid in [
        held.replace(complete, "SFM_GAME_PUPPET_SUCCEEDED puppet=last"),
        held.replace("failed=0", "failed=1"),
        held.replace("total=2", "total=0"),
        held.replace("COMPLETE failed", "COMPLETE_PENDING failed"),
        held.replace("effective_gui_scale=3", "effective_gui_scale=0"),
        held.replace("logical_width=640", "logical_width=unknown"),
        format!("{held}\n{complete}"),
        format!("{held}\nSFM_GAME_PUPPET_FAILED puppet=earlier error=assertion"),
        format!("{held}\n{viewport}"),
    ] {
        assert!(
            validate_game_puppet_completion(&invalid, launch_log, GamePuppetKeepOpen::Forever)
                .is_err(),
            "accepted invalid held output: {invalid}"
        );
    }
}

#[test]
fn neogradle_routes_mod_descriptors_to_mod_discovery() -> eyre::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("dependency.jar");
    for (entry, is_mod) in [
        ("example/Library.class", false),
        ("META-INF/neoforge.mods.toml", true),
        ("META-INF/mods.toml", true),
    ] {
        let mut jar = zip::ZipWriter::new(std::fs::File::create(&path)?);
        jar.start_file(entry, zip::write::SimpleFileOptions::default())?;
        jar.finish()?;
        assert_eq!(super::neogradle_has_mod_descriptor(&path)?, is_mod);
    }
    Ok(())
}

#[test]
fn solo_client_dependency_exclusion_applies_to_client_smoke() {
    let solo_options = RunOptions {
        client_solo: true,
        ..RunOptions::default()
    };
    let normal_options = RunOptions::default();

    assert!(!should_include_project_run_dependencies(
        RunKind::Client,
        &solo_options
    ));
    assert!(!should_include_project_run_dependencies(
        RunKind::ClientSmoke,
        &solo_options
    ));
    assert!(should_include_plain_run_dependencies(
        RunKind::Client,
        &solo_options
    ));
    assert!(should_include_plain_run_dependencies(
        RunKind::ClientSmoke,
        &solo_options
    ));
    assert!(should_include_plain_run_dependencies(
        RunKind::ClientPuppet,
        &solo_options
    ));
    assert!(should_include_project_run_dependencies(
        RunKind::ClientPuppet,
        &solo_options
    ));
    assert!(should_include_project_run_dependencies(
        RunKind::GameTestServer,
        &solo_options
    ));
    assert!(should_include_project_run_dependencies(
        RunKind::Client,
        &normal_options
    ));
}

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
fn client_automation_timing_sets_expected_properties() {
    let mut default_properties = BTreeMap::new();
    apply_client_automation_timing_properties(
        &mut default_properties,
        RunKind::ClientPuppet,
        &RunOptions::default(),
    );
    assert_eq!(
        default_properties
            .get("sfm.clientRun.keepOpenSeconds")
            .map(String::as_str),
        Some("25")
    );

    let mut forever_properties = BTreeMap::new();
    apply_client_automation_timing_properties(
        &mut forever_properties,
        RunKind::ClientPuppet,
        &RunOptions {
            client_puppet_keep_open: ClientPuppetKeepOpen::Forever,
            ..RunOptions::default()
        },
    );
    assert_eq!(
        forever_properties
            .get("sfm.clientRun.keepOpenSeconds")
            .map(String::as_str),
        Some("-1")
    );

    let mut preview_properties = BTreeMap::new();
    apply_client_automation_timing_properties(
        &mut preview_properties,
        RunKind::GameTestPreview,
        &RunOptions::default(),
    );
    assert_eq!(
        preview_properties
            .get("sfm.clientRun.keepOpenSeconds")
            .map(String::as_str),
        Some("0")
    );
    assert_eq!(
        preview_properties
            .get("sfm.clientRun.titleExitSeconds")
            .map(String::as_str),
        Some("1")
    );

    let mut preview_hold_properties = BTreeMap::new();
    apply_client_automation_timing_properties(
        &mut preview_hold_properties,
        RunKind::GameTestPreview,
        &RunOptions {
            game_puppet_keep_open: GamePuppetKeepOpen::Countdown { seconds: 300 },
            ..RunOptions::default()
        },
    );
    assert_eq!(
        preview_hold_properties
            .get("sfm.clientRun.keepOpenSeconds")
            .map(String::as_str),
        Some("300")
    );
    assert_eq!(
        preview_hold_properties
            .get("sfm.clientRun.titleExitSeconds")
            .map(String::as_str),
        Some("1")
    );

    let mut client_properties = BTreeMap::new();
    apply_client_automation_timing_properties(
        &mut client_properties,
        RunKind::Client,
        &RunOptions {
            client_puppet_keep_open: ClientPuppetKeepOpen::Countdown { seconds: 300 },
            ..RunOptions::default()
        },
    );
    assert!(!client_properties.contains_key("sfm.clientRun.keepOpenSeconds"));
}

#[test]
fn game_puppet_launch_timeout_keeps_the_watchdog_unless_held_forever() {
    assert_eq!(
        game_puppet_launch_timeout(&RunOptions::default()),
        Some(Duration::from_mins(15))
    );
    assert_eq!(
        game_puppet_launch_timeout(&RunOptions {
            game_puppet_keep_open: GamePuppetKeepOpen::Countdown { seconds: 300 },
            ..RunOptions::default()
        }),
        Some(Duration::from_mins(20))
    );
    assert_eq!(
        game_puppet_launch_timeout(&RunOptions {
            game_puppet_keep_open: GamePuppetKeepOpen::Forever,
            ..RunOptions::default()
        }),
        None
    );
}

#[test]
fn client_title_screen_sets_title_screen_property() {
    let run_options = RunOptions {
        client_title_screen: Some(ClientTitleScreen::InputDiag),
        ..RunOptions::default()
    };
    let mut client_properties = BTreeMap::new();
    apply_client_title_screen_property(&mut client_properties, RunKind::Client, &run_options);
    assert_eq!(
        client_properties
            .get("sfm.clientRun.titleScreen")
            .map(String::as_str),
        Some("input-diag")
    );

    let mut smoke_properties = BTreeMap::new();
    apply_client_title_screen_property(&mut smoke_properties, RunKind::ClientSmoke, &run_options);
    assert!(!smoke_properties.contains_key("sfm.clientRun.titleScreen"));

    let mut disabled_properties = BTreeMap::new();
    apply_client_title_screen_property(
        &mut disabled_properties,
        RunKind::Client,
        &RunOptions::default(),
    );
    assert!(!disabled_properties.contains_key("sfm.clientRun.titleScreen"));
}

#[test]
fn projected_client_title_uses_exact_key_only_for_graphical_runs() {
    let key = "sfm-dev/mc-1.21.1";
    let mut properties = BTreeMap::new();
    apply_client_projection_key_property(&mut properties, RunKind::Client, Some(key));
    assert_eq!(
        properties
            .get("sfm.clientRun.projectionKey")
            .map(String::as_str),
        Some(key)
    );
    properties.clear();
    apply_client_projection_key_property(&mut properties, RunKind::GameTestPreview, Some(key));
    assert_eq!(
        properties
            .get("sfm.clientRun.projectionKey")
            .map(String::as_str),
        Some(key)
    );
    properties.clear();
    apply_client_projection_key_property(&mut properties, RunKind::Client, None);
    assert!(properties.is_empty());
    apply_client_projection_key_property(&mut properties, RunKind::GameTestServer, Some(key));
    assert!(properties.is_empty());
}

#[test]
fn game_test_bisect_partitions_candidates_evenly() {
    let candidates = ["a", "b", "c", "d", "e"]
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();

    assert_eq!(
        partition_game_test_candidates(&candidates, 2),
        vec![
            vec!["a".to_string(), "b".to_string(), "c".to_string()],
            vec!["d".to_string(), "e".to_string()]
        ]
    );
    assert_eq!(
        partition_game_test_candidates(&candidates, 4),
        vec![
            vec!["a".to_string(), "b".to_string()],
            vec!["c".to_string()],
            vec!["d".to_string()],
            vec!["e".to_string()]
        ]
    );
}

#[test]
fn game_test_log_parsers_extract_selected_and_failed_names() {
    let unfiltered_output = "\
[12:00:00] [Server thread/INFO] [ca.teamdman.sfm/SFM]: Discovered SFM game test: move_1_stack
[12:00:00] [Server thread/INFO] [ca.teamdman.sfm/SFM]: Generated SFM game test: wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall
[12:00:01] [Server thread/INFO] [minecraft/GameTestServer]: 1 required tests failed :(
[12:00:01] [Server thread/INFO] [minecraft/GameTestServer]: - wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall
[12:00:01] [Server thread/INFO] [minecraft/GameTestServer]: ====================================
";

    assert_eq!(
        extract_sfm_game_test_names(unfiltered_output),
        vec![
            "move_1_stack".to_string(),
            "wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall".to_string()
        ]
    );
    assert_eq!(
        extract_failed_gametest_names(unfiltered_output),
        vec!["wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall".to_string()]
    );

    let filtered_output = "\
[12:00:00] [Server thread/INFO] [ca.teamdman.sfm/SFM]: Discovered SFM game test: move_1_stack
[12:00:00] [Server thread/INFO] [ca.teamdman.sfm/SFM]: Generated SFM game test: wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall
[12:00:00] [Server thread/INFO] [ca.teamdman.sfm/SFM]: Selected SFM game test: sfm:wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall
[12:00:01] [Server thread/INFO] [minecraft/GameTestServer]: 1 required tests failed :(
[12:00:01] [Server thread/INFO] [minecraft/GameTestServer]: - wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall
[12:00:01] [Server thread/INFO] [minecraft/GameTestServer]: ====================================
";

    assert_eq!(
        extract_sfm_game_test_names(filtered_output),
        vec!["wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall".to_string()]
    );
}

#[test]
fn graphical_client_runs_use_relaxed_program_timing() {
    assert_eq!(RunKind::Client.game_test_max_program_run_millis(), "1000");
    assert_eq!(
        RunKind::ClientSmoke.game_test_max_program_run_millis(),
        "1000"
    );
    assert_eq!(
        RunKind::ClientPuppet.game_test_max_program_run_millis(),
        "1000"
    );
    assert_eq!(
        RunKind::GameTestServer.game_test_max_program_run_millis(),
        "150"
    );
    assert_eq!(RunKind::Server.game_test_max_program_run_millis(), "150");
}

#[test]
fn game_test_server_runs_keep_retry_attempts_for_bisect_consistency() {
    assert_eq!(run_max_launch_attempts(RunKind::GameTestServer), 3);
    assert_eq!(run_max_launch_attempts(RunKind::ClientPuppet), 1);
    assert_eq!(run_max_launch_attempts(RunKind::Client), 1);
}

#[test]
fn split_minecraft_runtime_keeps_duplicate_vanilla_resources() {
    let neoforge_entries = BTreeSet::from([
        "assets/minecraft/atlases/blocks.json".to_string(),
        "assets/minecraft/atlases/items.json".to_string(),
        "net/minecraft/client/Minecraft.class".to_string(),
        "net/neoforged/neoforge/NeoForge.class".to_string(),
        "META-INF/services/example.Service".to_string(),
    ]);

    assert!(should_keep_split_minecraft_runtime_entry(
        "assets/minecraft/atlases/blocks.json",
        &neoforge_entries
    ));
    assert!(should_keep_split_minecraft_runtime_entry(
        "assets/minecraft/atlases/items.json",
        &neoforge_entries
    ));
    assert!(!should_keep_split_minecraft_runtime_entry(
        "net/minecraft/client/Minecraft.class",
        &neoforge_entries
    ));
    assert!(!should_keep_split_minecraft_runtime_entry(
        "net/neoforged/neoforge/NeoForge.class",
        &neoforge_entries
    ));
    assert!(!should_keep_split_minecraft_runtime_entry(
        "META-INF/services/example.Service",
        &neoforge_entries
    ));
}

#[test]
fn junit_runtime_includes_vanilla_resources_and_preserves_project_precedence() {
    let project = PathBuf::from("project");
    let resources = PathBuf::from("run/client-extra.jar");
    let classpath = super::build_junit_runtime_classpath(
        &project,
        resources.clone(),
        [
            PathBuf::from("forge/dev-compile.jar"),
            project.join("classes"),
            resources.clone(),
            PathBuf::from("junit-api.jar"),
            PathBuf::from("junit-api.jar"),
        ],
    );

    assert_eq!(
        classpath,
        vec![
            project.join("test/classes"),
            project.join("test/resources"),
            project.join("staged-resources"),
            project.join("classes"),
            resources,
            PathBuf::from("forge/dev-compile.jar"),
            PathBuf::from("junit-api.jar"),
        ]
    );
}

#[test]
fn source_excludes_match_files_and_directories() {
    let excludes = vec![
        "ca/teamdman/sfm/common/compat/SFMMekanismCompat.java".to_string(),
        "ca/teamdman/sfm/common/program/linting/compat/mekanism".to_string(),
        "ca/teamdman/sfm/generated/**".to_string(),
    ];

    assert!(is_excluded_source(
        "ca/teamdman/sfm/common/compat/SFMMekanismCompat.java",
        &excludes
    ));
    assert!(is_excluded_source(
        "ca/teamdman/sfm/common/program/linting/compat/mekanism/MekanismSidednessProgramLinter.java",
        &excludes
    ));
    assert!(is_excluded_source(
        "ca/teamdman/sfm/generated/Generated.java",
        &excludes
    ));
    assert!(!is_excluded_source(
        "ca/teamdman/sfm/common/program/linting/compat/other/Other.java",
        &excludes
    ));
}

#[test]
fn project_tools_include_default_antlr_classpath_without_a_declared_codegen_dependency() {
    let mut coordinates = Vec::new();

    super::add_project_tool_coordinates(&mut coordinates, &[])
        .expect("default ANTLR toolchain should be supported");

    assert_eq!(coordinates.len(), 8);
    assert!(coordinates.iter().any(|(id, coordinate, _)| {
        id.0 == "antlr-tool" && coordinate.to_string() == "org.antlr:antlr4:4.9.1"
    }));
}

#[test]
fn detects_loader_toolchain_from_versioned_dependencies() {
    let forge = vec![super::ParsedDependency {
        configuration: "minecraft".to_string(),
        coordinate: MavenCoordinate::parse("net.minecraftforge:forge:1.19.2-43.4.0")
            .expect("coordinate should parse"),
        bundle: None,
        artifact_treatment:
            crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::Plain,
        data_run_policy: crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Exclude,
    }];
    let forge_plan = resolve_loader_toolchain(&forge, "1.19.2", "43.4.0")
        .expect("forge toolchain should resolve");
    assert_eq!(forge_plan.kind, LoaderToolchainKind::ForgeGradleForge);
    assert_eq!(
        forge_plan.userdev_coordinate,
        "net.minecraftforge:forge:1.19.2-43.4.0:userdev"
    );

    let transitional_neoforge = vec![super::ParsedDependency {
        configuration: "minecraft".to_string(),
        coordinate: MavenCoordinate::parse("net.neoforged:forge:1.20.1-47.1.65")
            .expect("coordinate should parse"),
        bundle: None,
        artifact_treatment:
            crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::Plain,
        data_run_policy: crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Exclude,
    }];
    let transitional_plan = resolve_loader_toolchain(&transitional_neoforge, "1.20.1", "47.1.65")
        .expect("transitional neoforge toolchain should resolve");
    assert_eq!(
        transitional_plan.kind,
        LoaderToolchainKind::ForgeGradleNeoForgeGroup
    );
    assert_eq!(
        transitional_plan.userdev_coordinate,
        "net.neoforged:forge:1.20.1-47.1.65:userdev"
    );

    let neogradle = vec![super::ParsedDependency {
        configuration: "minecraft".to_string(),
        coordinate: MavenCoordinate::parse("net.neoforged:neoforge:20.2.86")
            .expect("coordinate should parse"),
        bundle: None,
        artifact_treatment:
            crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::Plain,
        data_run_policy: crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Exclude,
    }];
    let neogradle_plan = resolve_loader_toolchain(&neogradle, "1.20.2", "20.2.86")
        .expect("neogradle toolchain should resolve");
    assert_eq!(neogradle_plan.kind, LoaderToolchainKind::NeoGradleUserdev);
    assert_eq!(
        neogradle_plan.userdev_coordinate,
        "net.neoforged:neoforge:20.2.86:userdev"
    );
}

#[test]
fn forge_project_dependency_planning_includes_plain_compile_inputs() {
    let forge_toolchain = LoaderToolchainPlan {
        kind: LoaderToolchainKind::ForgeGradleForge,
        base_coordinate: "net.minecraftforge:forge:1.19.2-43.4.0".to_string(),
        userdev_coordinate: "net.minecraftforge:forge:1.19.2-43.4.0:userdev".to_string(),
        sources_coordinate: Some("net.minecraftforge:forge:1.19.2-43.4.0:sources".to_string()),
        universal_coordinate: Some("net.minecraftforge:forge:1.19.2-43.4.0:universal".to_string()),
    };

    let mekanism_api = super::ParsedDependency {
        configuration: "implementation".to_string(),
        coordinate: MavenCoordinate::parse("mekanism:Mekanism:1.19.2-10.3.8.477:api")
            .expect("coordinate should parse"),
        bundle: None,
        artifact_treatment:
            crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::Plain,
        data_run_policy: crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Exclude,
    };
    assert!(super::should_plan_project_dependency(
        &forge_toolchain,
        &mekanism_api
    ));

    let minecraft_base = super::ParsedDependency {
        configuration: "minecraft".to_string(),
        coordinate: MavenCoordinate::parse("net.minecraftforge:forge:1.19.2-43.4.0")
            .expect("coordinate should parse"),
        bundle: None,
        artifact_treatment:
            crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::Plain,
        data_run_policy: crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Exclude,
    };
    assert!(!super::should_plan_project_dependency(
        &forge_toolchain,
        &minecraft_base
    ));

    let test_only = super::ParsedDependency {
        configuration: "testImplementation".to_string(),
        coordinate: MavenCoordinate::parse("org.junit.jupiter:junit-jupiter-api:5.10.0")
            .expect("coordinate should parse"),
        bundle: None,
        artifact_treatment:
            crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::Plain,
        data_run_policy: crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Exclude,
    };
    assert!(!super::should_plan_project_dependency(
        &forge_toolchain,
        &test_only
    ));
}

#[test]
fn forge_deobfuscation_only_transforms_loader_managed_mods() {
    let mut dependency = DependencyPlan {
        configuration: "implementation".to_owned(),
        bundle: None,
        artifact_treatment:
            crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::Plain,
        data_run_policy: crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Exclude,
        notation: "example:api:1".to_owned(),
        resolved_notation: "example:api:1".to_owned(),
        source: DependencySource::Maven,
        cache_path: PathBuf::from("api.jar"),
        url: None,
        dynamic_version: false,
    };
    assert!(!super::requires_forge_dependency_deobf(&dependency));
    dependency.artifact_treatment =
        crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::LoaderManagedMod;
    assert!(super::requires_forge_dependency_deobf(&dependency));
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
        let metadata_text = std::str::from_utf8(metadata_bytes).expect("metadata UTF-8");
        let metadata: super::JarJarMetadata =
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
        bundle: Some(
            crate::toolchain_lockfile_schema::version::v3::BundlePolicyV3 {
                accepted_version_range: accepted_version_range.to_string(),
                artifact_version: artifact_version.to_string(),
                is_obfuscated: false,
            },
        ),
        artifact_treatment:
            crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::Plain,
        data_run_policy: crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Exclude,
        notation: coordinate.to_string(),
        resolved_notation: coordinate.to_string(),
        source: DependencySource::Maven,
        cache_path: path.to_path_buf(),
        url: None,
        dynamic_version: false,
    }
}

#[test]
fn v3_dependency_projection_preserves_semantic_treatment_and_scope() {
    let lockfile = crate::toolchain_lockfile_schema::read_current(include_str!(
        "../../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json"
    ))
    .expect("v3 fixture");
    let projected = super::project_v3_dependencies(&lockfile).expect("v3 projection");

    let cc: Vec<_> = projected
        .iter()
        .filter(|dependency| {
            dependency.coordinate.to_string() == "org.squiddev:cc-tweaked-1.19.2:1.101.3"
        })
        .collect();
    assert_eq!(cc.len(), 2);
    assert!(cc.iter().all(|dependency| dependency.loader_managed()));
    assert!(cc.iter().all(|dependency| {
        dependency.data_run_policy
            == crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Include
    }));
    assert_eq!(
        cc.iter()
            .map(|dependency| dependency.configuration.as_str())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from(["gametestImplementation", "implementation"])
    );

    let mekanism_api = projected
        .iter()
        .find(|dependency| {
            dependency.coordinate.to_string() == "mekanism:Mekanism:1.19.2-10.3.8.477:api"
        })
        .expect("Mekanism API projection");
    assert_eq!(mekanism_api.configuration, "implementation");
    assert!(!mekanism_api.loader_managed());
    let vox_java = projected
        .iter()
        .find(|dependency| {
            dependency.coordinate.to_string() == "org.facet:teamy-vox-java:0.10.0-rc.7"
        })
        .expect("Vox Java projection");
    assert_eq!(vox_java.configuration, "implementation");
    assert!(!vox_java.loader_managed());
    assert_eq!(
        vox_java.data_run_policy,
        crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Include
    );
    let solo_smoke_plain: Vec<_> = projected
        .iter()
        .filter(|dependency| {
            !dependency.loader_managed()
                && dependency_selected_for_run(
                    &dependency.configuration,
                    dependency.data_run_policy,
                    RunKind::ClientSmoke,
                )
                && !is_api_classifier(&dependency.coordinate)
        })
        .map(|dependency| dependency.coordinate.to_string())
        .collect();
    assert!(
        solo_smoke_plain
            .iter()
            .any(|coordinate| { coordinate == "org.facet:teamy-vox-java:0.10.0-rc.7" })
    );
    assert!(
        !solo_smoke_plain
            .iter()
            .any(|coordinate| coordinate.starts_with("mekanism:Mekanism:"))
    );
    assert!(projected.iter().any(|dependency| {
        dependency.configuration == "minecraft"
            && dependency.coordinate.to_string() == "net.minecraftforge:forge:1.19.2-43.4.0"
    }));
    assert!(projected.iter().any(|dependency| {
        dependency.configuration == "antlr"
            && dependency.coordinate.to_string() == "org.antlr:antlr4:4.9.1"
    }));
    assert!(!projected.iter().any(|dependency| {
        dependency.coordinate.to_string() == "org.vineflower:vineflower:1.12.0"
    }));
}

#[test]
fn parses_maven_metadata_versions() {
    let versions = parse_maven_versions(
        "<metadata><versioning><versions><version>1.0.0</version><version>1.0.1</version></versions></versioning></metadata>",
    );
    assert_eq!(versions, vec!["1.0.0", "1.0.1"]);
}

#[test]
fn compares_numeric_version_segments() {
    assert_eq!(compare_version_text("1.2.10", "1.2.9"), Ordering::Greater);
}

#[test]
fn diagnostic_counts_prefer_compiler_summary_lines() {
    let counts = diagnostic_counts_from_log_text(
        "src/Main.java:1: error: cannot find symbol\n\
         src/Main.java:2: warning: [unchecked] unchecked conversion\n\
         3 errors\n\
         100 warnings\n",
    );

    assert_eq!(counts.errors, 3);
    assert_eq!(counts.warnings, 100);
}

#[test]
fn diagnostic_counts_fall_back_to_diagnostic_lines() {
    let counts = diagnostic_counts_from_log_text(
        "error: first failure\n\
         note: this is informational\n\
         warning: first warning\n\
         [ERROR] second failure\n",
    );

    assert_eq!(counts.errors, 2);
    assert_eq!(counts.warnings, 1);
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
fn facet_json_roundtrips_artifact_lockfile_and_provenance() {
    let provenance = minimal_provenance();
    let provenance_json =
        facet_json::to_string_pretty(&provenance).expect("provenance should serialize");
    assert!(provenance_json.contains("remote-maven"));
    let parsed_provenance: ArtifactProvenance =
        facet_json::from_str(&provenance_json).expect("provenance should parse");
    assert_eq!(parsed_provenance.hash, provenance.hash);

    let lockfile = ArtifactLockfile {
        neoform: None,
        schema_version: crate::toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
        minecraft_version: "1.19.2".to_string(),
        maven_cache_dir: PathBuf::from("build/sfm-toolchain/maven"),
        allow_local_artifact_cache: false,
        repositories: vec![Repository {
            name: "Forge".to_string(),
            url: "https://maven.minecraftforge.net".to_string(),
        }],
        dependencies: vec![DependencyLockEntry {
            configuration: "implementation".to_string(),
            notation: "curse.maven:example-1:2.0".to_string(),
            resolved_notation: "curse.maven:example-1:2.0".to_string(),
            source: DependencySource::CurseMaven,
            dynamic_version: false,
            cache_path: PathBuf::from("artifact.jar"),
        }],
        artifacts: vec![ArtifactLockEntry {
            coordinate: Some("g:a:1".to_string()),
            source: ArtifactSource::RemoteMaven,
            repository: Some("Forge".to_string()),
            url: Some("https://example.test/a.jar".to_string()),
            cache_path: PathBuf::from("a.jar"),
            original_path: None,
            source_relative_path: None,
            source_git: None,
            source_build: None,
            hash: provenance.hash,
            weak: None,
        }],
    };
    let json = facet_json::to_string_pretty(&lockfile).expect("lockfile should serialize");
    assert!(json.contains("remote-maven"));
    let parsed: ArtifactLockfile = facet_json::from_str(&json).expect("lockfile should parse");
    assert_eq!(parsed.artifacts[0].source, ArtifactSource::RemoteMaven);
}

#[test]
fn migrated_common_cache_lockfile_does_not_duplicate_old_cache_entries() {
    let test_dir = TestDir::new("common-cache-lockfile-dedupe");
    let common_cache = test_dir.path.join("sfm-cache").join("minecraft-toolchain");
    let maven_cache = common_cache.join("maven");
    let artifact_path = maven_cache.join("g").join("a").join("1").join("a-1.jar");
    fs::create_dir_all(artifact_path.parent().expect("artifact should have parent"))
        .expect("artifact parent should be created");
    fs::write(&artifact_path, b"artifact").expect("artifact should be written");

    let legacy_sha1 = legacy_sha1_hash("1e5dcbb59b753cb1d46e234d8f6180285b8b86ad");
    let provenance = ArtifactProvenance {
        schema_version: 1,
        source: ArtifactSource::RemoteMaven,
        coordinate: Some("g:a:1".to_string()),
        repository: Some("Forge".to_string()),
        url: Some("https://example.test/a-1.jar".to_string()),
        original_path: None,
        source_relative_path: None,
        source_git: None,
        source_build: None,
        hash: legacy_sha1,
    };
    fs::write(
        artifact_path.with_file_name("a-1.jar.sfm-provenance.json"),
        facet_json::to_string_pretty(&provenance).expect("provenance should serialize"),
    )
    .expect("provenance should be written");

    let mut plan = minimal_plan_for_paths();
    plan.common_cache_dir = common_cache;
    plan.maven_cache_dir = maven_cache.clone();
    plan.artifacts = Vec::new();
    plan.dependencies = vec![DependencyPlan {
        configuration: "implementation".to_string(),
        bundle: None,
        artifact_treatment:
            crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::Plain,
        data_run_policy: crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Include,
        notation: "g:a:1".to_string(),
        resolved_notation: "g:a:1".to_string(),
        source: DependencySource::Maven,
        cache_path: artifact_path,
        url: Some("https://example.test/a-1.jar".to_string()),
        dynamic_version: false,
    }];
    plan.lockfile = Some(ArtifactLockfile {
        neoform: None,
        schema_version: crate::toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
        minecraft_version: plan.minecraft_version.to_string(),
        maven_cache_dir: PathBuf::from("build/sfm-toolchain/maven"),
        allow_local_artifact_cache: false,
        repositories: Vec::new(),
        dependencies: Vec::new(),
        artifacts: vec![ArtifactLockEntry {
            coordinate: Some("g:a:1".to_string()),
            source: ArtifactSource::RemoteMaven,
            repository: Some("Forge".to_string()),
            url: Some("https://example.test/a-1.jar".to_string()),
            cache_path: PathBuf::from("build/sfm-toolchain/maven/g/a/1/a-1.jar"),
            original_path: None,
            source_relative_path: None,
            source_git: None,
            source_build: None,
            hash: legacy_sha1,
            weak: None,
        }],
    });

    let lockfile = build_artifact_lockfile(&plan, &[]).expect("lockfile should build");
    let matching_entries = lockfile
        .artifacts
        .iter()
        .filter(|artifact| artifact.coordinate.as_deref() == Some("g:a:1"))
        .collect::<Vec<_>>();

    assert_eq!(matching_entries.len(), 1);
    assert_eq!(
        matching_entries[0].cache_path,
        PathBuf::from("$sfm-cache/maven/g/a/1/a-1.jar")
    );
}

#[test]
fn run_extra_cache_artifacts_are_written_to_lockfile() {
    let test_dir = TestDir::new("run-extra-cache-lockfile");
    let common_cache = test_dir.path.join("sfm-cache");
    let maven_cache = common_cache.join("maven");
    let artifact_path = maven_cache
        .join("com")
        .join("electronwill")
        .join("night-config")
        .join("core")
        .join("3.8.3")
        .join("core-3.8.3.jar");
    fs::create_dir_all(artifact_path.parent().expect("artifact should have parent"))
        .expect("artifact parent should be created");
    fs::write(&artifact_path, b"night-config-core").expect("artifact should be written");
    let hash = ContentHash::from_bytes(b"night-config-core", ContentHashAlgorithm::Blake3);
    let provenance = ArtifactProvenance {
        schema_version: 1,
        source: ArtifactSource::RemoteMaven,
        coordinate: Some("com.electronwill.night-config:core:3.8.3".to_string()),
        repository: Some("NeoForge".to_string()),
        url: Some(
            "https://maven.neoforged.net/releases/com/electronwill/night-config/core/3.8.3/core-3.8.3.jar"
                .to_string(),
        ),
        original_path: None,
        source_relative_path: None,
        source_git: None,
        source_build: None,
        hash,
    };
    fs::write(
        artifact_path.with_file_name("core-3.8.3.jar.sfm-provenance.json"),
        facet_json::to_string_pretty(&provenance).expect("provenance should serialize"),
    )
    .expect("provenance should be written");

    let unprovenanced_cache_file = common_cache.join("run").join("generated.jar");
    fs::create_dir_all(
        unprovenanced_cache_file
            .parent()
            .expect("cache file should have parent"),
    )
    .expect("cache file parent should be created");
    fs::write(&unprovenanced_cache_file, b"generated").expect("cache file should be written");

    let mut plan = minimal_plan_for_paths();
    plan.common_cache_dir = common_cache;
    plan.maven_cache_dir = maven_cache;
    plan.artifacts = Vec::new();
    plan.dependencies = Vec::new();

    let lockfile = build_artifact_lockfile(&plan, &[artifact_path, unprovenanced_cache_file])
        .expect("lockfile should build");

    assert_eq!(lockfile.artifacts.len(), 1);
    assert_eq!(
        lockfile.artifacts[0].coordinate.as_deref(),
        Some("com.electronwill.night-config:core:3.8.3")
    );
    assert_eq!(
        lockfile.artifacts[0].cache_path,
        PathBuf::from("$sfm-cache/maven/com/electronwill/night-config/core/3.8.3/core-3.8.3.jar")
    );
    assert_eq!(lockfile.artifacts[0].hash, hash);
}

#[test]
fn prepare_existing_artifact_quarantines_wrong_sha1() {
    let test_dir = TestDir::new("prepare-existing-artifact");
    let artifact = test_dir.path.join("artifact.jar");
    fs::write(&artifact, b"bad").expect("artifact should be written");

    let expected_hash = ContentHash::from_bytes(b"good", ContentHashAlgorithm::Blake3);
    prepare_existing_artifact_for_reuse(&artifact, Some(&expected_hash))
        .expect("corrupt artifact should be quarantined");

    assert!(!artifact.exists());
    let bad_entries = matching_siblings(&artifact, "bad");
    assert_eq!(bad_entries.len(), 1);
    assert_eq!(
        fs::read(&bad_entries[0]).expect("bad artifact should remain readable"),
        b"bad"
    );
}

#[test]
fn copy_file_to_path_checked_skips_existing_valid_artifact() {
    let test_dir = TestDir::new("copy-file-skips-existing-valid");
    let source = test_dir.path.join("source.jar");
    let destination = test_dir.path.join("artifact.jar");
    fs::write(&source, b"bad").expect("source should be written");
    fs::write(&destination, b"good").expect("destination should be written");

    let expected_hash = ContentHash::from_bytes(b"good", ContentHashAlgorithm::Blake3);
    copy_file_to_path_checked(&source, &destination, Some(&expected_hash))
        .expect("valid destination should skip copying the bad source");

    assert_eq!(
        fs::read(&destination).expect("destination should remain readable"),
        b"good"
    );
    assert_eq!(
        ContentHash::from_path(&destination, ContentHashAlgorithm::Blake3)
            .expect("destination should hash"),
        expected_hash
    );
    assert!(matching_siblings(&destination, "tmp").is_empty());
}

#[test]
fn copy_file_to_path_checked_waits_and_reuses_artifact_created_by_lock_holder() {
    let test_dir = TestDir::new("copy-file-waits-for-valid-final");
    let source = test_dir.path.join("source.jar");
    let destination = test_dir.path.join("artifact.jar");
    fs::write(&source, b"bad").expect("source should be written");
    let expected_hash = ContentHash::from_bytes(b"good", ContentHashAlgorithm::Blake3);
    let lock_path = artifact_lock_path(&destination).expect("artifact should have lock path");
    let lock =
        ArtifactLock::acquire(&lock_path, destination.display().to_string()).expect("first lock");

    let thread_source = source.clone();
    let thread_destination = destination.clone();
    let thread_expected_hash = expected_hash;
    let started = Instant::now();
    let waiter = thread::spawn(move || {
        copy_file_to_path_checked(
            &thread_source,
            &thread_destination,
            Some(&thread_expected_hash),
        )
    });

    thread::sleep(Duration::from_millis(50));
    fs::write(&destination, b"good").expect("lock holder should write final artifact");
    drop(lock);
    waiter
        .join()
        .expect("waiter thread should finish")
        .expect("waiter should reuse valid final artifact");

    assert!(started.elapsed() >= Duration::from_millis(40));
    assert_eq!(
        fs::read(&destination).expect("destination should remain readable"),
        b"good"
    );
    assert_eq!(
        ContentHash::from_path(&destination, ContentHashAlgorithm::Blake3)
            .expect("destination should hash"),
        expected_hash
    );
    assert!(matching_siblings(&destination, "tmp").is_empty());
}

#[test]
fn resolver_cache_hit_waits_for_writer_lock_before_reading() {
    let test_dir = TestDir::new("resolver-cache-hit-waits-for-writer");
    let coordinate =
        MavenCoordinate::parse("example.group:artifact:1.0.0").expect("coordinate should parse");
    let resolver = Resolver::new(
        test_dir.path.join("maven"),
        Vec::new(),
        false,
        false,
        Vec::new(),
        None,
        None,
        test_cancellation_token(),
    )
    .expect("resolver should build");
    let cache_path = resolver.cache_path_for(&coordinate);
    fs::create_dir_all(cache_path.parent().expect("cache path should have parent"))
        .expect("cache parent should be created");
    fs::write(&cache_path, b"cached").expect("cached artifact should be written");
    let lock_path = artifact_lock_path(&cache_path).expect("artifact should have lock path");
    let writer_lock =
        ArtifactLock::acquire(&lock_path, cache_path.display().to_string()).expect("writer lock");

    let started = Instant::now();
    let waiter = thread::spawn(move || {
        resolver.resolve_artifact(
            ArtifactId::from("cached-artifact"),
            &coordinate,
            ArtifactPurpose::from("resolver test"),
        )
    });

    thread::sleep(Duration::from_millis(50));
    drop(writer_lock);
    let artifact = waiter
        .join()
        .expect("resolver thread should finish")
        .expect("cached artifact should resolve");

    assert!(started.elapsed() >= Duration::from_millis(40));
    assert_eq!(artifact.cache_path, cache_path);
    assert_eq!(
        artifact.sha1,
        Some(ContentHash::from_bytes(
            b"cached",
            ContentHashAlgorithm::Blake3
        ))
    );
}

#[test]
fn resolver_reuses_validated_cursemaven_cache_offline() {
    let test_dir = TestDir::new("resolver-cursemaven-offline-cache");
    let coordinate = MavenCoordinate::parse("curse.maven:mekanism-268560:4644795")
        .expect("CurseMaven coordinate should parse");
    let bytes = b"validated CurseMaven artifact";
    let hash = ContentHash::from_bytes(bytes, ContentHashAlgorithm::Blake3);
    let lockfile = ArtifactLockfile {
        neoform: None,
        schema_version: crate::toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
        minecraft_version: "1.19.2".to_owned(),
        maven_cache_dir: PathBuf::from("$sfm-cache/maven"),
        allow_local_artifact_cache: false,
        repositories: vec![Repository {
            name: "cursemaven".to_owned(),
            url: "http://127.0.0.1:1".to_owned(),
        }],
        dependencies: Vec::new(),
        artifacts: vec![ArtifactLockEntry {
            coordinate: Some(coordinate.to_string()),
            source: ArtifactSource::RemoteMaven,
            repository: Some("cursemaven".to_owned()),
            url: Some(
                "https://www.cursemaven.com/curse/maven/mekanism-268560/4644795/mekanism-268560-4644795.jar"
                    .to_owned(),
            ),
            cache_path: PathBuf::from(
                "$sfm-cache/maven/curse/maven/mekanism-268560/4644795/mekanism-268560-4644795.jar",
            ),
            original_path: None,
            source_relative_path: None,
            source_git: None,
            source_build: None,
            hash,
            weak: None,
        }],
    };
    let resolver = Resolver::new(
        test_dir.path.join("maven"),
        lockfile.repositories.clone(),
        false,
        false,
        Vec::new(),
        Some(lockfile),
        None,
        test_cancellation_token(),
    )
    .expect("resolver should build");
    let cache_path = resolver.cache_path_for(&coordinate);
    fs::create_dir_all(cache_path.parent().expect("cache parent should exist"))
        .expect("cache parent should be created");
    fs::write(&cache_path, bytes).expect("validated cache artifact should be written");

    let artifact = resolver
        .resolve_artifact(
            ArtifactId::from("mekanism-main"),
            &coordinate,
            ArtifactPurpose::from("runtime"),
        )
        .expect("valid cache should resolve without contacting the unavailable repository");

    assert!(!artifact.downloaded);
    assert_eq!(artifact.provenance.source, ArtifactSource::RemoteMaven);
    assert_eq!(artifact.repository.as_deref(), Some("cursemaven"));
    assert_eq!(artifact.sha1, Some(hash));
}

#[test]
fn resolver_refreshes_cursemaven_from_locked_url_before_repository_candidates() {
    let test_dir = TestDir::new("resolver-cursemaven-locked-direct-url");
    let coordinate = MavenCoordinate::parse("curse.maven:jade-324717:8068368")
        .expect("CurseMaven coordinate should parse");
    let bytes = b"locked direct CurseForge artifact";
    let hash = ContentHash::from_bytes(bytes, ContentHashAlgorithm::Blake3);
    let (url, server) = serve_http_bodies(vec![bytes.to_vec()]);
    let lockfile = ArtifactLockfile {
        neoform: None,
        schema_version: crate::toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
        minecraft_version: "26.1.2".to_owned(),
        maven_cache_dir: PathBuf::from("$sfm-cache/maven"),
        allow_local_artifact_cache: false,
        repositories: vec![Repository {
            name: "CurseMaven".to_owned(),
            url: "http://127.0.0.1:1".to_owned(),
        }],
        dependencies: Vec::new(),
        artifacts: vec![ArtifactLockEntry {
            coordinate: Some(coordinate.to_string()),
            source: ArtifactSource::RemoteMaven,
            repository: Some("CurseMaven".to_owned()),
            url: Some(url.clone()),
            cache_path: PathBuf::from(
                "$sfm-cache/maven/curse/maven/jade-324717/8068368/jade-324717-8068368.jar",
            ),
            original_path: None,
            source_relative_path: None,
            source_git: None,
            source_build: None,
            hash,
            weak: None,
        }],
    };
    let resolver = Resolver::new(
        test_dir.path.join("maven"),
        lockfile.repositories.clone(),
        true,
        false,
        Vec::new(),
        None,
        Some(lockfile),
        test_cancellation_token(),
    )
    .expect("resolver should build");

    let artifact = resolver
        .resolve_artifact(
            ArtifactId::from("jade-main"),
            &coordinate,
            ArtifactPurpose::from("runtime"),
        )
        .expect("locked URL should refresh without contacting the unavailable repository");
    server.join().expect("test server should finish");

    assert!(artifact.downloaded);
    assert_eq!(
        fs::read(&artifact.cache_path).expect("artifact should read"),
        bytes
    );
    assert_eq!(artifact.provenance.source, ArtifactSource::RemoteMaven);
    assert_eq!(artifact.repository.as_deref(), Some("CurseMaven"));
    assert_eq!(artifact.url.as_deref(), Some(url.as_str()));
    assert_eq!(artifact.sha1, Some(hash));
}

#[test]
fn resolver_imports_from_explicit_project_artifact_source() {
    let test_dir = TestDir::new("resolver-explicit-artifact-source");
    let source_root = test_dir.path.join("source-project");
    let libs_dir = source_root.join("build").join("libs");
    fs::create_dir_all(&libs_dir).expect("source build libs should be created");
    let coordinate = MavenCoordinate::parse("example.group:artifact:1.0.0:sources")
        .expect("classifier coordinate should parse");
    let source_artifact = libs_dir.join(coordinate.file_name());
    fs::write(&source_artifact, b"explicit source").expect("source artifact should be written");
    run_git(&source_root, ["init"]);
    run_git(&source_root, ["config", "user.name", "SFM Test"]);
    run_git(
        &source_root,
        ["config", "user.email", "sfm-test@example.test"],
    );
    run_git(
        &source_root,
        [
            "remote",
            "add",
            "origin",
            "https://example.test/sfm/source-project.git",
        ],
    );
    run_git(&source_root, ["add", "."]);
    crate::git_fixture::commit(&source_root, "initial artifact");

    let resolver = Resolver::new(
        test_dir.path.join("maven-cache"),
        Vec::new(),
        false,
        false,
        vec![source_root],
        None,
        None,
        test_cancellation_token(),
    )
    .expect("resolver should build");
    let artifact = resolver
        .resolve_artifact(
            ArtifactId::from("explicit-source"),
            &coordinate,
            ArtifactPurpose::from("explicit source test"),
        )
        .expect("artifact should import from explicit source");

    assert_eq!(
        fs::read(&artifact.cache_path).expect("cache artifact should be readable"),
        b"explicit source"
    );
    assert_eq!(artifact.provenance.source, ArtifactSource::ExplicitSource);
    assert_eq!(
        artifact.provenance.original_path.as_deref(),
        Some(source_artifact.as_path())
    );
    let expected_source_relative_path =
        Path::new("build").join("libs").join(coordinate.file_name());
    assert_eq!(
        artifact.provenance.source_relative_path.as_deref(),
        Some(expected_source_relative_path.as_path())
    );
    assert_eq!(
        artifact
            .provenance
            .source_git
            .as_ref()
            .and_then(|source_git| source_git.remote_url.as_deref()),
        Some("https://example.test/sfm/source-project.git")
    );
    assert_eq!(
        artifact.repository.as_deref(),
        Some("explicit-artifact-source")
    );
}

#[test]
fn resolver_prefers_explicit_artifact_source_over_locked_source_build() {
    let test_dir = TestDir::new("resolver-explicit-source-priority");
    let source_root = test_dir.path.join("source-project");
    let libs_dir = source_root.join("build").join("libs");
    fs::create_dir_all(&libs_dir).expect("source build libs should be created");
    let coordinate =
        MavenCoordinate::parse("example.group:artifact:1.0.0").expect("coordinate should parse");
    let source_artifact = libs_dir.join(coordinate.file_name());
    fs::write(&source_artifact, b"explicit source")
        .expect("explicit source artifact should be written");
    run_git(&source_root, ["init"]);
    run_git(&source_root, ["config", "user.name", "SFM Test"]);
    run_git(
        &source_root,
        ["config", "user.email", "sfm-test@example.test"],
    );
    run_git(&source_root, ["add", "."]);
    crate::git_fixture::commit(&source_root, "explicit source artifact");
    let commit = git_stdout_test(&source_root, ["rev-parse", "HEAD"]);
    let source_build = SourceBuildProvenance {
        build_system: SourceBuildSystem::GradleWrapper,
        tasks: vec!["jar".to_string()],
        environment: BTreeMap::new(),
        output_path: Path::new("build").join("libs").join(coordinate.file_name()),
    };
    let hash = ContentHash::from_bytes(b"explicit source", ContentHashAlgorithm::Blake3);
    let lockfile = ArtifactLockfile {
        neoform: None,
        schema_version: crate::toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
        minecraft_version: "1.19.2".to_string(),
        maven_cache_dir: PathBuf::from("$sfm-cache").join("maven"),
        allow_local_artifact_cache: false,
        repositories: vec![Repository {
            name: "maven-central".to_string(),
            url: "http://127.0.0.1:1".to_string(),
        }],
        dependencies: Vec::new(),
        artifacts: vec![ArtifactLockEntry {
            coordinate: Some(coordinate.to_string()),
            source: ArtifactSource::SourceBuild,
            repository: Some("source-build".to_string()),
            url: None,
            cache_path: PathBuf::from("$sfm-cache")
                .join("maven/example/group/artifact/1.0.0/artifact-1.0.0.jar"),
            original_path: None,
            source_relative_path: Some(source_build.output_path.clone()),
            source_git: Some(super::SourceGitProvenance {
                root: source_root.clone(),
                commit,
                branch: "main".to_string(),
                dirty: false,
                remote_url: None,
            }),
            source_build: Some(source_build),
            hash,
            weak: None,
        }],
    };

    let resolver = Resolver::new(
        test_dir.path.join("maven-cache"),
        lockfile.repositories.clone(),
        false,
        false,
        vec![source_root.clone()],
        None,
        Some(lockfile),
        test_cancellation_token(),
    )
    .expect("resolver should build");
    let artifact = resolver
        .resolve_artifact(
            ArtifactId::from("explicit-source-priority"),
            &coordinate,
            ArtifactPurpose::from("explicit source priority test"),
        )
        .expect("explicit artifact source should take priority");

    assert_eq!(artifact.provenance.source, ArtifactSource::ExplicitSource);
    assert_eq!(
        fs::read(&artifact.cache_path).expect("cached artifact should be readable"),
        b"explicit source"
    );
}

#[test]
fn explicit_source_mekanism_artifacts_record_source_build_commands() {
    let test_dir = TestDir::new("mekanism-source-build-provenance");
    let source_root = test_dir.path.join("Mekanism");
    let libs_dir = source_root.join("build").join("libs");
    fs::create_dir_all(&libs_dir).expect("source build libs should be created");
    fs::write(source_root.join("gradlew.bat"), "@echo off\r\n")
        .expect("gradle wrapper marker should be written");

    let main_coordinate = MavenCoordinate::parse("mekanism:Mekanism:26.1.2-10.8.0.86")
        .expect("main coordinate should parse");
    let api_coordinate = MavenCoordinate::parse("mekanism:Mekanism:26.1.2-10.8.0.86:api")
        .expect("api coordinate should parse");
    fs::write(libs_dir.join(main_coordinate.file_name()), b"mekanism main")
        .expect("main artifact should be written");
    fs::write(libs_dir.join(api_coordinate.file_name()), b"mekanism api")
        .expect("api artifact should be written");

    run_git(&source_root, ["init"]);
    run_git(&source_root, ["config", "user.name", "SFM Test"]);
    run_git(
        &source_root,
        ["config", "user.email", "sfm-test@example.test"],
    );
    run_git(
        &source_root,
        [
            "remote",
            "add",
            "origin",
            "https://github.com/mekanism/Mekanism/",
        ],
    );
    run_git(&source_root, ["add", "."]);
    crate::git_fixture::commit(&source_root, "initial mekanism artifacts");

    let resolver = Resolver::new(
        test_dir.path.join("maven-cache"),
        Vec::new(),
        false,
        false,
        vec![source_root],
        None,
        None,
        test_cancellation_token(),
    )
    .expect("resolver should build");
    let main_artifact = resolver
        .resolve_artifact(
            ArtifactId::from("mekanism-main"),
            &main_coordinate,
            ArtifactPurpose::from("mekanism main"),
        )
        .expect("main artifact should import from explicit source");
    let api_artifact = resolver
        .resolve_artifact(
            ArtifactId::from("mekanism-api"),
            &api_coordinate,
            ArtifactPurpose::from("mekanism api"),
        )
        .expect("api artifact should import from explicit source");

    assert_source_build(
        main_artifact
            .provenance
            .source_build
            .as_ref()
            .expect("main artifact should record source build"),
        "jar",
        "build/libs/Mekanism-26.1.2-10.8.0.86.jar",
    );
    assert_source_build(
        api_artifact
            .provenance
            .source_build
            .as_ref()
            .expect("api artifact should record source build"),
        "apiJar",
        "build/libs/Mekanism-26.1.2-10.8.0.86-api.jar",
    );
}

#[test]
fn explicit_source_vox_artifacts_record_cargo_source_build_commands() {
    let test_dir = TestDir::new("vox-cargo-source-build-provenance");
    let source_root = test_dir.path.join("facet");
    let artifact_path = Path::new("vox")
        .join("java")
        .join("target")
        .join("vox-java-0.10.0-rc.5.jar");
    fs::create_dir_all(source_root.join("vox").join("xtask"))
        .expect("Vox xtask directory should be created");
    fs::write(
        source_root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"vox/xtask\"]\n",
    )
    .expect("Cargo workspace marker should be written");
    fs::write(
        source_root.join("vox").join("xtask").join("Cargo.toml"),
        "[package]\nname = \"vox-xtask\"\nversion = \"0.1.0\"\n",
    )
    .expect("Vox xtask manifest should be written");
    fs::create_dir_all(
        source_root
            .join(&artifact_path)
            .parent()
            .expect("Vox artifact should have a parent"),
    )
    .expect("Vox artifact directory should be created");
    fs::write(source_root.join(&artifact_path), b"vox artifact")
        .expect("Vox artifact should be written");

    run_git(&source_root, ["init"]);
    run_git(&source_root, ["config", "user.name", "SFM Test"]);
    run_git(
        &source_root,
        ["config", "user.email", "sfm-test@example.test"],
    );
    run_git(
        &source_root,
        [
            "remote",
            "add",
            "origin",
            "https://github.com/facet-rs/facet.git",
        ],
    );
    run_git(&source_root, ["add", "."]);
    crate::git_fixture::commit(&source_root, "initial Vox artifact");
    let source_git = source_git_provenance(&source_root.join(&artifact_path))
        .expect("Vox source Git provenance should be available");

    let source_build = source_build_provenance(
        &ArtifactSource::ExplicitSource,
        Some("org.facet:vox-java:0.10.0-rc.5"),
        Some(&artifact_path),
        Some(&source_git),
    )
    .expect("Vox source should record a Cargo build recipe");

    assert_eq!(source_build.build_system, SourceBuildSystem::CargoCommand);
    assert_eq!(
        source_build.tasks,
        vec![
            "run",
            "--locked",
            "--package",
            "vox-xtask",
            "--",
            "package-java"
        ]
    );
    assert!(source_build.environment.is_empty());
    assert_eq!(source_build.output_path, artifact_path);
}

#[test]
fn cargo_source_build_target_dir_avoids_long_managed_checkout_paths() {
    let checkout = Path::new(
        r"C:\Users\Teamy\AppData\Local\teamdman\sfm-propagate-changes\cache\minecraft-toolchain\source-builds\facet-aa75598dabb2138b18365cdf0d97ca94a34c5319",
    );
    let root = Path::new("short");
    let target = cargo_source_build_target_dir(root, checkout);

    assert_eq!(target.file_name(), checkout.file_name());
    assert!(target.starts_with(root.join("sfm-cargo-target")));
    assert!(!target.starts_with(checkout));
}

#[test]
fn source_build_root_is_not_nested_in_the_managed_cache() {
    let checkout = Path::new(
        r"C:\Users\Teamy\AppData\Local\teamdman\sfm-propagate-changes\cache\minecraft-toolchain\source-builds\facet-aa75598dabb2138b18365cdf0d97ca94a34c5319",
    );

    let directory = tempfile::tempdir().unwrap();
    let mut host = MinecraftToolchainEnvironment::default();
    host.select_paths(directory.path(), directory.path().to_owned());
    assert!(!host.source_build_root().unwrap().starts_with(checkout));
    assert_eq!(host.source_build_root().unwrap(), directory.path());
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "source-build materialization is one end-to-end artifact resolver regression"
)]
fn resolver_materializes_locked_artifact_from_source_build() {
    let test_dir = TestDir::new("resolver-source-build-fallback");
    let source_root = test_dir.path.join("source-project");
    fs::create_dir_all(&source_root).expect("source root should be created");
    let coordinate =
        MavenCoordinate::parse("example.group:artifact:1.0.0").expect("coordinate should parse");
    let output_path = Path::new("build").join("libs").join("artifact-1.0.0.jar");
    write_fake_gradle_wrapper(&source_root, &output_path);
    run_git(&source_root, ["init"]);
    run_git(&source_root, ["config", "user.name", "SFM Test"]);
    run_git(
        &source_root,
        ["config", "user.email", "sfm-test@example.test"],
    );
    run_git(&source_root, ["add", "."]);
    crate::git_fixture::commit(&source_root, "fake source build");
    let commit = git_stdout_test(&source_root, ["rev-parse", "HEAD"]);
    let remote_url = "https://example.test/sfm-source-build-fixture".to_string();
    let repository = SourceCacheLayout::git(&remote_url, &commit).repository;
    let repository = test_dir.path.join(
        repository
            .strip_prefix(Path::new("$sfm-cache"))
            .expect("source cache layout should be portable"),
    );
    fs::create_dir_all(repository.parent().expect("managed repository parent"))
        .expect("managed repository parent should exist");
    let clone = Command::new("git")
        .args(["clone", "--bare"])
        .arg(&source_root)
        .arg(&repository)
        .output()
        .expect("offline fixture bare clone should start");
    assert!(
        clone.status.success(),
        "offline fixture bare clone failed: {}",
        String::from_utf8_lossy(&clone.stderr)
    );
    let source_build = SourceBuildProvenance {
        build_system: SourceBuildSystem::GradleWrapper,
        tasks: vec!["jar".to_string()],
        environment: BTreeMap::new(),
        output_path: output_path.clone(),
    };
    let lockfile = ArtifactLockfile {
        neoform: None,
        schema_version: crate::toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
        minecraft_version: "1.19.2".to_string(),
        maven_cache_dir: PathBuf::from("$sfm-cache").join("maven"),
        allow_local_artifact_cache: false,
        repositories: Vec::new(),
        dependencies: Vec::new(),
        artifacts: vec![ArtifactLockEntry {
            coordinate: Some(coordinate.to_string()),
            source: ArtifactSource::ExplicitSource,
            repository: Some("explicit-artifact-source".to_string()),
            url: None,
            cache_path: PathBuf::from("$sfm-cache")
                .join("maven/example/group/artifact/1.0.0/artifact-1.0.0.jar"),
            original_path: Some(source_root.join(&output_path)),
            source_relative_path: Some(output_path.clone()),
            source_git: Some(super::SourceGitProvenance {
                root: source_root.clone(),
                commit: commit.clone(),
                branch: "main".to_string(),
                dirty: false,
                remote_url: Some(remote_url.clone()),
            }),
            source_build: Some(source_build),
            hash: ContentHash::from_bytes(
                b"not-used-when-refreshing",
                ContentHashAlgorithm::Blake3,
            ),
            weak: None,
        }],
    };

    let resolver = Resolver::new(
        test_dir.path.join("maven-cache"),
        vec![Repository {
            name: "maven-central".to_string(),
            url: "http://127.0.0.1:1".to_string(),
        }],
        true,
        false,
        Vec::new(),
        None,
        Some(lockfile),
        test_cancellation_token(),
    )
    .expect("resolver should build");
    let artifact = resolver
        .resolve_artifact(
            ArtifactId::from("source-build"),
            &coordinate,
            ArtifactPurpose::from("source build test"),
        )
        .expect("artifact should materialize from source build");

    assert_eq!(artifact.provenance.source, ArtifactSource::SourceBuild);
    assert_eq!(artifact.repository, None);
    assert_eq!(artifact.url, None);
    assert_eq!(artifact.provenance.repository, None);
    assert_eq!(artifact.provenance.url, None);
    assert_eq!(
        String::from_utf8(fs::read(&artifact.cache_path).expect("artifact should read"))
            .expect("artifact should be utf8")
            .trim(),
        "source build artifact"
    );
    let checkout_key = SourceCacheLayout::git_checkout_key(&remote_url, &commit);
    assert_eq!(
        artifact
            .provenance
            .source_git
            .as_ref()
            .map(|source_git| source_git.root.clone()),
        Some(
            PathBuf::from("$sfm-cache")
                .join("source-builds-gix")
                .join(checkout_key)
        )
    );
    assert_eq!(
        artifact.provenance.source_relative_path.as_deref(),
        Some(output_path.as_path())
    );

    let mut plan = minimal_plan_for_paths();
    plan.common_cache_dir = test_dir.path.clone();
    plan.maven_cache_dir = test_dir.path.join("maven-cache");
    plan.repositories.clear();
    plan.dependencies.clear();
    plan.artifacts = vec![artifact];
    plan.lockfile = None;
    let projected = build_artifact_lockfile(&plan, &[])
        .expect("source-built artifact should project into a valid lock entry");
    let projected_artifact = projected
        .artifacts
        .iter()
        .find(|artifact| artifact.coordinate.as_deref() == Some(coordinate.to_string().as_str()))
        .expect("projected source-built artifact");
    assert_eq!(projected_artifact.source, ArtifactSource::SourceBuild);
    assert_eq!(projected_artifact.repository, None);
    assert_eq!(projected_artifact.url, None);
}

#[test]
fn cached_artifact_repairs_source_build_provenance_from_the_lock() {
    let test_dir = TestDir::new("resolver-repairs-source-build-provenance");
    let coordinate =
        MavenCoordinate::parse("org.facet:vox-java:0.10.0-rc.5").expect("coordinate should parse");
    let cache_path = test_dir
        .path
        .join("maven/org/facet/vox-java/0.10.0-rc.5/vox-java-0.10.0-rc.5.jar");
    fs::create_dir_all(cache_path.parent().expect("cache parent"))
        .expect("cache parent should be created");
    fs::write(&cache_path, b"vox-java").expect("cached artifact should be written");
    let hash = ContentHash::from_bytes(b"vox-java", ContentHashAlgorithm::Blake3);
    let output_path = PathBuf::from("vox/java/target/vox-java-0.10.0-rc.5.jar");
    let source_git = super::SourceGitProvenance {
        root: PathBuf::from("$sfm-cache/source-builds/facet-test"),
        commit: "0123456789abcdef0123456789abcdef01234567".to_string(),
        branch: "teamy/terminal-selection-paste".to_string(),
        dirty: false,
        remote_url: Some("https://github.com/TeamDman/facet".to_string()),
    };
    let source_build = SourceBuildProvenance {
        build_system: SourceBuildSystem::CargoCommand,
        tasks: vec!["package-java".to_string()],
        environment: BTreeMap::new(),
        output_path: output_path.clone(),
    };
    let lockfile = ArtifactLockfile {
        neoform: None,
        schema_version: crate::toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
        minecraft_version: "1.19.2".to_string(),
        maven_cache_dir: PathBuf::from("$sfm-cache/maven"),
        allow_local_artifact_cache: false,
        repositories: Vec::new(),
        dependencies: Vec::new(),
        artifacts: vec![ArtifactLockEntry {
            coordinate: Some(coordinate.to_string()),
            source: ArtifactSource::SourceBuild,
            repository: None,
            url: None,
            cache_path: PathBuf::from(
                "$sfm-cache/maven/org/facet/vox-java/0.10.0-rc.5/vox-java-0.10.0-rc.5.jar",
            ),
            original_path: None,
            source_relative_path: None,
            source_git: Some(source_git.clone()),
            source_build: Some(source_build.clone()),
            hash,
            weak: None,
        }],
    };
    let stale = ArtifactProvenance {
        schema_version: 1,
        source: ArtifactSource::SourceBuild,
        coordinate: Some(coordinate.to_string()),
        repository: None,
        url: None,
        original_path: None,
        source_relative_path: None,
        source_git: Some(source_git),
        source_build: Some(source_build),
        hash,
    };
    super::write_artifact_provenance(&cache_path, &stale)
        .expect("stale sidecar should be written for the fixture");

    let resolver = Resolver::new(
        test_dir.path.join("maven-cache"),
        Vec::new(),
        false,
        false,
        Vec::new(),
        Some(lockfile.clone()),
        None,
        test_cancellation_token(),
    )
    .expect("resolver should build");
    let artifact = resolver
        .cached_artifact_plan(
            &ArtifactId::from("vox-java"),
            &coordinate,
            cache_path.clone(),
            &ArtifactPurpose::from("source-build provenance repair"),
            hash,
        )
        .expect("cached artifact should resolve");

    assert_eq!(
        artifact.provenance.source_relative_path.as_deref(),
        Some(output_path.as_path())
    );
    assert_eq!(
        super::read_artifact_provenance(&cache_path)
            .expect("repaired sidecar should parse")
            .expect("repaired sidecar should exist")
            .source_relative_path
            .as_deref(),
        Some(output_path.as_path())
    );
    assert!(
        resolver
            .resolve_pom_runtime_dependencies(&coordinate)
            .is_err(),
        "source-build provenance alone must not authorize an empty runtime closure"
    );
    let mut malformed = lockfile;
    malformed.artifacts[0].source_build = None;
    let malformed_resolver = Resolver::new(
        test_dir.path.join("maven-cache"),
        Vec::new(),
        false,
        false,
        Vec::new(),
        Some(malformed),
        None,
        test_cancellation_token(),
    )
    .expect("resolver");
    assert!(
        malformed_resolver
            .resolve_pom_runtime_dependencies(&coordinate)
            .is_err(),
        "missing source-build provenance must not bypass POM admission"
    );
}

#[test]
fn artifact_refresh_preserves_v4_features_and_profiles() {
    let input = include_str!("../../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json");
    let before = crate::toolchain_lockfile_schema::parse_document(input)
        .expect("checked-in v4 lockfile")
        .into_v4();
    let effective = before
        .effective_lockfile("rust-toolchain")
        .expect("Rust profile should project");
    let resolved = project_v3_artifact_lockfile(
        &effective,
        "1.19.2",
        Path::new("$sfm-cache").join("maven").as_path(),
    )
    .expect("effective v4 lockfile should project into the resolver model");

    let output = refresh_maintained_lockfile_document(input, &resolved)
        .expect("artifact refresh should preserve the source schema");
    let after = crate::toolchain_lockfile_schema::parse_document(&output)
        .expect("refreshed document should remain valid v4")
        .into_v4();
    assert_eq!(after.schema_version, 4);
    assert_eq!(after.features, before.features);
    assert_eq!(after.profiles, before.profiles);
}

#[test]
fn candidate_repositories_use_canonical_lockfile_ids() {
    let resolver = Resolver::new(
        PathBuf::from("maven-cache"),
        vec![
            Repository {
                name: "modmaven".to_string(),
                url: "https://modmaven.example".to_string(),
            },
            Repository {
                name: "maven-central".to_string(),
                url: "https://central.example".to_string(),
            },
            Repository {
                name: "blamejared".to_string(),
                url: "https://blamejared.example".to_string(),
            },
            Repository {
                name: "jei".to_string(),
                url: "https://jei.example".to_string(),
            },
        ],
        false,
        false,
        Vec::new(),
        None,
        None,
        test_cancellation_token(),
    )
    .expect("resolver should build");

    let central_coordinate =
        MavenCoordinate::parse("org.example:artifact:1.0.0").expect("coordinate should parse");
    assert_eq!(
        resolver
            .candidate_repositories(&central_coordinate)
            .iter()
            .map(|repository| repository.name.as_str())
            .collect::<Vec<_>>(),
        vec!["maven-central"]
    );

    let jei_coordinate =
        MavenCoordinate::parse("mezz.jei:jei-1.19.2:1.0.0").expect("coordinate should parse");
    assert_eq!(
        resolver
            .candidate_repositories(&jei_coordinate)
            .iter()
            .map(|repository| repository.name.as_str())
            .collect::<Vec<_>>(),
        vec!["blamejared", "jei"]
    );
}

fn assert_source_build(source_build: &SourceBuildProvenance, task: &str, output_path: &str) {
    assert_eq!(source_build.build_system, SourceBuildSystem::GradleWrapper);
    assert_eq!(source_build.tasks, vec![task.to_string()]);
    assert_eq!(
        source_build.environment.get("BUILD_NUMBER"),
        Some(&"86".to_string())
    );
    assert_eq!(source_build.output_path, PathBuf::from(output_path));
}

#[test]
fn source_git_provenance_records_checkout_state() {
    let test_dir = TestDir::new("source-git-provenance");
    let repo = test_dir.path.join("source-project");
    fs::create_dir_all(&repo).expect("repo dir should be created");
    run_git(&repo, ["init"]);
    run_git(&repo, ["config", "user.name", "SFM Test"]);
    run_git(&repo, ["config", "user.email", "sfm-test@example.test"]);
    run_git(
        &repo,
        [
            "remote",
            "add",
            "origin",
            "https://example.test/sfm/source-project.git",
        ],
    );

    let artifact = repo.join("build").join("libs").join("artifact.jar");
    fs::create_dir_all(artifact.parent().expect("artifact should have parent"))
        .expect("artifact parent should be created");
    fs::write(&artifact, b"artifact").expect("artifact should be written");
    run_git(&repo, ["add", "."]);
    crate::git_fixture::commit(&repo, "initial artifact");

    let clean = source_git_provenance(&artifact).expect("clean provenance should be available");
    assert_eq!(
        fs::canonicalize(&clean.root).expect("git root should canonicalize"),
        fs::canonicalize(&repo).expect("repo should canonicalize")
    );
    assert_eq!(clean.commit.len(), 40);
    assert!(!clean.branch.is_empty());
    assert!(!clean.dirty);
    assert_eq!(
        clean.remote_url.as_deref(),
        Some("https://example.test/sfm/source-project.git")
    );

    fs::write(repo.join("untracked.txt"), b"dirty").expect("dirty file should be written");
    let dirty = source_git_provenance(&artifact).expect("dirty provenance should be available");
    assert_eq!(dirty.commit, clean.commit);
    assert!(dirty.dirty);
}

#[test]
fn copy_file_to_path_checked_rejects_temp_sha1_failure() {
    let test_dir = TestDir::new("copy-file-temp-sha1-failure");
    let source = test_dir.path.join("source.jar");
    let destination = test_dir.path.join("artifact.jar");
    fs::write(&source, b"bad").expect("source should be written");

    let expected_hash = ContentHash::from_bytes(b"good", ContentHashAlgorithm::Blake3);
    let error = copy_file_to_path_checked(&source, &destination, Some(&expected_hash))
        .expect_err("bad source should fail expected content hash validation");

    assert!(
        error.to_string().contains("Copied local artifact"),
        "{error:?}"
    );
    assert!(!destination.exists());
    assert!(matching_siblings(&destination, "tmp").is_empty());
}

#[test]
fn copy_file_to_path_checked_replaces_bad_final_artifact_and_cleans_bad_file() {
    let test_dir = TestDir::new("copy-file-replaces-bad-final");
    let source = test_dir.path.join("source.jar");
    let destination = test_dir.path.join("artifact.jar");
    fs::write(&source, b"good").expect("source should be written");
    fs::write(&destination, b"bad").expect("destination should be written");

    let expected_hash = ContentHash::from_bytes(b"good", ContentHashAlgorithm::Blake3);
    copy_file_to_path_checked(&source, &destination, Some(&expected_hash))
        .expect("good source should replace corrupt artifact");

    assert_eq!(
        fs::read(&destination).expect("destination should remain readable"),
        b"good"
    );
    assert!(matching_siblings(&destination, "bad").is_empty());
}

#[test]
fn download_to_path_retries_after_temp_sha1_failure() {
    let test_dir = TestDir::new("download-retry-temp-sha1-failure");
    let destination = test_dir.path.join("artifact.jar");
    let expected_hash = ContentHash::from_bytes(b"good", ContentHashAlgorithm::Blake3);
    let (url, server) = serve_http_bodies(vec![b"bad".to_vec(), b"good".to_vec()]);
    let cancellation_token = test_cancellation_token();

    download_to_path_overwrite_with_expected_hash(
        None,
        &cancellation_token,
        &Client::new(),
        &url,
        &destination,
        false,
        &expected_hash,
    )
    .expect("download should retry and write good artifact");
    server.join().expect("test server should finish");

    assert_eq!(
        fs::read(&destination).expect("destination should remain readable"),
        b"good"
    );
    assert_eq!(
        ContentHash::from_path(&destination, ContentHashAlgorithm::Blake3)
            .expect("destination should hash"),
        expected_hash
    );
    assert!(matching_siblings(&destination, "tmp").is_empty());
}

#[test]
fn replace_artifact_file_replaces_existing_destination_under_lock() {
    let test_dir = TestDir::new("replace-existing-artifact");
    let destination = test_dir.path.join("artifact.jar");
    let temporary = test_dir.path.join("artifact.jar.tmp");
    fs::write(&destination, b"old").expect("destination should be written");
    fs::write(&temporary, b"new").expect("temporary should be written");
    let lock_path = artifact_lock_path(&destination).expect("artifact should have lock path");
    let _lock =
        ArtifactLock::acquire(&lock_path, destination.display().to_string()).expect("writer lock");

    replace_artifact_file(&temporary, &destination).expect("artifact should be replaced");

    assert_eq!(
        fs::read(&destination).expect("destination should be readable"),
        b"new"
    );
    assert!(!temporary.exists());
}

#[cfg(windows)]
#[test]
fn replace_artifact_file_retries_transient_windows_sharing() {
    use std::os::windows::fs::OpenOptionsExt as _;
    let test_dir = TestDir::new("replace-sharing-artifact");
    let destination = test_dir.path.join("artifact.jar");
    let temporary = test_dir.path.join("artifact.jar.tmp");
    fs::write(&temporary, b"verified bytes").expect("temporary should be written");
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&temporary)
        .expect("temporary should be held without delete sharing");
    let release = thread::spawn(move || {
        thread::sleep(Duration::from_millis(150));
        drop(held);
    });
    replace_artifact_file(&temporary, &destination).expect("short sharing hold should clear");
    release.join().expect("holding thread should finish");
    assert_eq!(fs::read(&destination).unwrap(), b"verified bytes");
    assert!(!temporary.exists());
}

#[test]
fn write_unique_temp_file_uses_artifact_sibling() {
    let test_dir = TestDir::new("write-unique-temp-file");
    let artifact = test_dir.path.join("artifact.jar");

    let first = write_unique_temp_file(&artifact, b"first").expect("first temp should be written");
    let second =
        write_unique_temp_file(&artifact, b"second").expect("second temp should be written");

    assert_ne!(first, second);
    assert_eq!(first.parent(), artifact.parent());
    assert_eq!(second.parent(), artifact.parent());
    assert_eq!(fs::read(first).expect("first temp should read"), b"first");
    assert_eq!(
        fs::read(second).expect("second temp should read"),
        b"second"
    );
}

#[test]
fn parallel_targets_return_plans_in_input_order() {
    let fixture = tempfile::tempdir().unwrap();
    let first_root = fixture.path().join("first");
    let second_root = fixture.path().join("second");
    for root in [&first_root, &second_root] {
        fs::create_dir_all(root.join("cache")).unwrap();
        fs::write(root.join("cache/console.log"), b"1 warning\n").unwrap();
    }
    let (second_finished, await_second) = std::sync::mpsc::sync_channel(1);
    let await_second = std::sync::Mutex::new(await_second);
    let options = test_build_options(Parallelism::Parallel { limit: 2 });
    let cancellation_token = test_cancellation_token();
    let targets = vec![
        test_worktree_target("1.19.2", first_root.to_str().unwrap()),
        test_worktree_target("1.20.1", second_root.to_str().unwrap()),
    ];

    let summary = execute_targets_parallel(
        &options,
        targets,
        "test_parallel_targets",
        2,
        &cancellation_token,
        |_options, target, _cancellation_token| {
            let mut plan = minimal_plan_for_paths();
            // Report generation scans this directory. Never inherit the
            // serialization fixture's example developer-cache path.
            plan.cache_dir = target.worktree_path.join("cache");
            plan.branch_name = Some(target.branch.clone());
            plan.identity = BuildProjectIdentity::Worktree {
                branch: target.branch.clone(),
                root: target.worktree_path.as_path().to_path_buf(),
            };
            if target.branch.as_ref() == "1.19.2" {
                await_second
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(10))
                    .expect("second target must prepare its plan before the first returns");
            } else {
                second_finished.send(()).unwrap();
            }
            Ok(plan)
        },
    )
    .expect("parallel execution should succeed");

    let branches = summary
        .plans
        .iter()
        .map(|plan| plan.branch_name.as_ref().expect("legacy branch").as_ref())
        .collect::<Vec<_>>();
    assert_eq!(branches, vec!["1.19.2", "1.20.1"]);
    assert_eq!(summary.reports.len(), 2);
    assert!(
        summary
            .reports
            .iter()
            .all(|report| report.warning_count == 1)
    );
}

#[test]
fn parallel_targets_stop_starting_after_cancellation() {
    let fixture = tempfile::tempdir().unwrap();
    let options = test_build_options(Parallelism::Parallel { limit: 1 });
    let targets = vec![
        test_worktree_target("1.19.2", fixture.path().join("first").to_str().unwrap()),
        test_worktree_target("1.20.1", fixture.path().join("second").to_str().unwrap()),
    ];
    let started = Arc::new(AtomicUsize::new(0));
    let cancellation_token = CancellationToken::new();
    let execute_cancellation_token = cancellation_token.clone();
    let execute_started = Arc::clone(&started);

    let error = execute_targets_parallel_with_cancellation(
        &options,
        targets,
        "test_parallel_cancelled_targets",
        1,
        move |_options, target, _cancellation_token| {
            execute_started.fetch_add(1, AtomicOrdering::Relaxed);
            let mut plan = minimal_plan_for_paths();
            plan.cache_dir = target.worktree_path.join("cache");
            plan.branch_name = Some(target.branch.clone());
            plan.identity = BuildProjectIdentity::Worktree {
                branch: target.branch.clone(),
                root: target.worktree_path.as_path().to_path_buf(),
            };
            execute_cancellation_token.request_cancel("Operation cancelled by Ctrl+C");
            Ok(plan)
        },
        &cancellation_token,
    )
    .expect_err("parallel execution should report cancellation");

    assert_eq!(started.load(AtomicOrdering::Relaxed), 1);
    assert!(error.to_string().contains("Operation cancelled by Ctrl+C"));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "BuildPlan JSON fixture is intentionally explicit"
)]
fn facet_json_serializes_plan_without_embedded_lockfile() {
    let artifact = minimal_artifact();
    let plan = BuildPlan {
        host: Default::default(),
        java_trust: Default::default(),
        schema_version: 1,
        mode: "plan".to_string(),
        branch_name: Some(BranchName::from("1.19.2")),
        minecraft_version: MinecraftVersion::parse("1.19.2").expect("version should parse"),
        worktree_path: Some(PathBuf::from("D:/Repos/Minecraft/SFM/repos2/1.19.2")),
        minecraft_dir: PathBuf::from("platform/minecraft"),
        gradle_output_jar: PathBuf::from("build/libs/sfm.jar"),
        rust_output_jar: PathBuf::from("build/libs/sfm-rust.jar"),
        output_name: None,
        reuse_named_candidate: false,
        cache_dir: PathBuf::from("build/sfm-toolchain"),
        derived_cache_root: None,
        cache_owner: None,
        pinned_sdk: None,
        common_cache_dir: PathBuf::from("sfm-cache/minecraft-toolchain"),
        state_dir: PathBuf::from("build/sfm-toolchain/state"),
        maven_cache_dir: PathBuf::from("sfm-cache/minecraft-toolchain/maven"),
        minecraft_cache_dir: PathBuf::from("sfm-cache/minecraft-toolchain/minecraft"),
        minecraft_version_cache_dir: PathBuf::from(
            "sfm-cache/minecraft-toolchain/minecraft/versions/1.19.2",
        ),
        minecraft_assets_dir: PathBuf::from("sfm-cache/minecraft-toolchain/minecraft/assets"),
        minecraft_libraries_dir: PathBuf::from("sfm-cache/minecraft-toolchain/minecraft/libraries"),
        lockfile_path: PathBuf::from("sfm-toolchain.lock.json"),
        lockfile: Some(ArtifactLockfile {
            neoform: None,
            schema_version: crate::toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
            minecraft_version: "1.19.2".to_string(),
            maven_cache_dir: PathBuf::from("build/sfm-toolchain/maven"),
            allow_local_artifact_cache: false,
            repositories: Vec::new(),
            dependencies: Vec::new(),
            artifacts: Vec::new(),
        }),
        java: JavaPlan {
            executable: PathBuf::from("java"),
            home: None,
            version_output: "openjdk version \"17\"".to_string(),
            major_version: 17,
            selection: "legacy-discovery".to_string(),
            pin_url: None,
            pin_sha512: None,
            pin_spec_identity: None,
            execution_identity: None,
            java_trust_sha256: None,
        },
        java_release: 17,
        refresh: false,
        rebuild_shared_mcp: false,
        allow_local_artifact_cache: false,
        artifact_sources: Vec::new(),
        properties: BTreeMap::new(),
        repositories: Vec::new(),
        loader_toolchain: LoaderToolchainPlan {
            kind: LoaderToolchainKind::ForgeGradleForge,
            base_coordinate: "net.minecraftforge:forge:1.19.2-43.4.0".to_string(),
            userdev_coordinate: "net.minecraftforge:forge:1.19.2-43.4.0:userdev".to_string(),
            sources_coordinate: Some("net.minecraftforge:forge:1.19.2-43.4.0:sources".to_string()),
            universal_coordinate: Some(
                "net.minecraftforge:forge:1.19.2-43.4.0:universal".to_string(),
            ),
        },
        artifacts: vec![artifact.clone()],
        minecraft: MinecraftPlan {
            version_manifest: Some(artifact.clone()),
            version_json: artifact.clone(),
            client_jar_url: "https://example.test/client.jar".to_string(),
            server_jar_url: "https://example.test/server.jar".to_string(),
            client_mappings_url: Some("https://example.test/client.txt".to_string()),
            server_mappings_url: Some("https://example.test/server.txt".to_string()),
            libraries_count: 0,
            authenticated_inputs: None,
        },
        forge_userdev: Some(super::ForgeUserdevPlan {
            artifact: artifact.clone(),
            spec: Some(1),
            mcp: Some("de.oceanlabs.mcp:mcp_config:1@zip".to_string()),
            neo_form: None,
            sources: None,
            universal: None,
            binpatcher: None,
            patches: None,
            patches_original_prefix: None,
            patches_modified_prefix: None,
            access_transformers: Vec::new(),
            side_strippers: Vec::new(),
            modules: Vec::new(),
            libraries: Vec::new(),
            module_count: 0,
            library_count: 0,
            test_libraries: Vec::new(),
            run_configs: Vec::new(),
        }),
        mcp_config: Some(McpConfigPlan {
            artifact,
            joined_steps: vec!["downloadManifest".to_string()],
            function_coordinates: BTreeMap::new(),
            function_count: 0,
            data_keys: Vec::new(),
            library_count: 0,
        }),
        dependencies: vec![DependencyPlan {
            configuration: "implementation".to_string(),
            bundle: None,
            artifact_treatment:
                crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::Plain,
            data_run_policy:
                crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Include,
            notation: "g:a:1".to_string(),
            resolved_notation: "g:a:1".to_string(),
            source: DependencySource::Maven,
            cache_path: PathBuf::from("a.jar"),
            url: None,
            dynamic_version: false,
        }],
        graph: vec![GraphNode {
            id: "resolve-project-config".to_string(),
            kind: "planning".to_string(),
            status: NodeStatus::Ready,
            inputs: Vec::new(),
            outputs: Vec::new(),
            rebuild_reason: "test".to_string(),
        }],
        artifact_portability: ArtifactPortabilityAudit::default(),
        warnings: Vec::new(),
        catalog_project: None,
        identity: BuildProjectIdentity::Worktree {
            branch: BranchName::from("1.19.2"),
            root: PathBuf::from("D:/Repos/Minecraft/SFM/repos2/1.19.2"),
        },
    };

    let json = facet_json::to_string_pretty(&plan).expect("plan should serialize");
    assert!(json.contains("rust_output_jar"));
    assert!(json.contains("common_cache_dir"));
    assert!(json.contains("artifact_portability"));
    assert!(!json.contains("\"lockfile\""));
}

#[test]
fn portable_cache_path_uses_sfm_cache_prefix_for_common_cache() {
    let plan = minimal_plan_for_paths();
    let common_artifact = PathBuf::from("D:/sfm-cache/minecraft-toolchain/maven/g/a/1/a.jar");
    let local_artifact = PathBuf::from(
        "D:/Repos/Minecraft/SFM/repos2/1.19.2/platform/minecraft/build/sfm-toolchain/project/a.jar",
    );

    assert_eq!(
        portable_cache_path(&plan, &common_artifact),
        PathBuf::from("$sfm-cache/maven/g/a/1/a.jar")
    );
    assert_eq!(
        portable_cache_path(&plan, &local_artifact),
        PathBuf::from("build/sfm-toolchain/project/a.jar")
    );
}

#[test]
fn artifact_portability_audit_reports_explicit_sources() {
    let source_path = PathBuf::from("G:/Programming/Repos/Mekanism/build/libs/Mekanism.jar");
    let mut plan = minimal_plan_for_paths();
    plan.artifacts[0].provenance.source = ArtifactSource::ExplicitSource;
    plan.artifacts[0].provenance.repository = Some("explicit-artifact-source".to_string());
    plan.artifacts[0].provenance.original_path = Some(source_path.clone());

    let audit = artifact_portability_audit(&plan).expect("audit should build");

    assert!(!audit.fresh_slate_portable);
    assert_eq!(audit.total_artifacts, 1);
    assert_eq!(audit.portable_artifacts, 0);
    assert_eq!(audit.non_portable_artifacts, 1);
    assert_eq!(audit.explicit_source_artifacts, 1);
    assert_eq!(audit.issues[0].source, ArtifactSource::ExplicitSource);
    assert_eq!(
        audit.issues[0].original_path.as_deref(),
        Some(source_path.as_path())
    );

    plan.artifact_portability = audit;
    let error = enforce_portable_artifacts(&plan)
        .expect_err("explicit source should fail portable enforcement");
    assert!(
        error
            .to_string()
            .contains("provide the same source with --artifact-source"),
        "{error:?}"
    );
}

#[test]
fn artifact_portability_audit_treats_source_build_as_portable() {
    let mut plan = minimal_plan_for_paths();
    plan.artifacts[0].provenance.source = ArtifactSource::SourceBuild;
    plan.artifacts[0].provenance.repository = Some("source-build".to_string());
    plan.artifacts[0].provenance.original_path = None;
    plan.artifacts[0].provenance.source_relative_path =
        Some(Path::new("build").join("libs").join("artifact-1.0.0.jar"));
    plan.artifacts[0].provenance.source_git = Some(super::SourceGitProvenance {
        root: PathBuf::from("$sfm-cache")
            .join("source-builds")
            .join("abc123"),
        commit: "abcdef".to_string(),
        branch: "main".to_string(),
        dirty: false,
        remote_url: Some("https://example.test/source.git".to_string()),
    });
    plan.artifacts[0].provenance.source_build = Some(SourceBuildProvenance {
        build_system: SourceBuildSystem::GradleWrapper,
        tasks: vec!["jar".to_string()],
        environment: BTreeMap::new(),
        output_path: Path::new("build").join("libs").join("artifact-1.0.0.jar"),
    });

    let audit = artifact_portability_audit(&plan).expect("audit should build");

    assert!(audit.fresh_slate_portable);
    assert_eq!(audit.total_artifacts, 1);
    assert_eq!(audit.portable_artifacts, 1);
    assert_eq!(audit.non_portable_artifacts, 0);
    assert!(audit.issues.is_empty());
}

#[test]
fn artifact_portability_audit_reads_dependency_provenance() {
    let test_dir = TestDir::new("artifact-portability-dependency-provenance");
    let artifact_path = test_dir.path.join("maven").join("local-only.jar");
    fs::create_dir_all(artifact_path.parent().expect("artifact should have parent"))
        .expect("artifact parent should be created");
    fs::write(&artifact_path, b"local only").expect("artifact should be written");
    let provenance = ArtifactProvenance {
        schema_version: 1,
        source: ArtifactSource::LocalGradleModuleCache,
        coordinate: Some("example:local-only:1.0.0".to_string()),
        repository: Some("local-gradle-module-cache".to_string()),
        url: None,
        original_path: Some(PathBuf::from(
            "C:/Users/Teamy/.gradle/caches/local-only.jar",
        )),
        source_relative_path: None,
        source_git: None,
        source_build: None,
        hash: ContentHash::from_bytes(b"local only", ContentHashAlgorithm::Blake3),
    };
    fs::write(
        artifact_path.with_file_name("local-only.jar.sfm-provenance.json"),
        facet_json::to_string_pretty(&provenance).expect("provenance should serialize"),
    )
    .expect("provenance should be written");

    let mut plan = minimal_plan_for_paths();
    plan.artifacts.clear();
    plan.dependencies = vec![DependencyPlan {
        configuration: "implementation".to_string(),
        bundle: None,
        artifact_treatment:
            crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3::Plain,
        data_run_policy: crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Include,
        notation: "example:local-only:1.0.0".to_string(),
        resolved_notation: "example:local-only:1.0.0".to_string(),
        source: DependencySource::Maven,
        cache_path: artifact_path,
        url: None,
        dynamic_version: false,
    }];

    let audit = artifact_portability_audit(&plan).expect("audit should build");

    assert!(!audit.fresh_slate_portable);
    assert_eq!(audit.total_artifacts, 1);
    assert_eq!(audit.local_cache_artifacts, 1);
    assert_eq!(
        audit.issues[0].source,
        ArtifactSource::LocalGradleModuleCache
    );
    assert!(
        audit.issues[0]
            .remediation
            .contains("configured remote repository")
    );
}

#[test]
fn artifact_audit_verifies_sfm_cache_lockfile_artifact() {
    let test_dir = TestDir::new("artifact-audit-sfm-cache");
    let minecraft_dir = test_dir
        .path
        .join("worktree")
        .join("platform")
        .join("minecraft");
    let common_cache = test_dir.path.join("sfm-cache").join("minecraft-toolchain");
    let cache_path = common_cache
        .join("maven")
        .join("g")
        .join("a")
        .join("1")
        .join("a-1.jar");
    fs::create_dir_all(cache_path.parent().expect("artifact should have parent"))
        .expect("artifact parent should be created");
    fs::write(&cache_path, b"remote artifact").expect("artifact should be written");
    let hash = ContentHash::from_path(&cache_path, ContentHashAlgorithm::Blake3)
        .expect("artifact should hash");
    let lockfile_path = minecraft_dir.join("sfm-toolchain.lock.json");
    fs::create_dir_all(&minecraft_dir).expect("minecraft dir should be created");
    write_test_artifact_lockfile(
        &lockfile_path,
        &common_cache,
        vec![ArtifactLockEntry {
            coordinate: Some("g:a:1".to_string()),
            source: ArtifactSource::RemoteMaven,
            repository: Some("Test".to_string()),
            url: Some("https://example.test/g/a/1/a-1.jar".to_string()),
            cache_path: PathBuf::from("$sfm-cache").join("maven/g/a/1/a-1.jar"),
            original_path: None,
            source_relative_path: None,
            source_git: None,
            source_build: None,
            hash,
            weak: None,
        }],
        Vec::new(),
    );

    let report = audit_artifact_lockfile(
        &lockfile_path,
        &minecraft_dir,
        &common_cache,
        Some("1.19.2"),
        false,
        &CancellationToken::new(),
    )
    .expect("artifact audit should run");

    assert!(report.passed);
    assert!(report.fresh_slate_portable);
    assert_eq!(report.total_artifacts, 3);
    assert_eq!(report.verified_artifacts, 3);
    assert_eq!(report.error_count, 0);
    assert_eq!(report.warning_count, 0);
}

#[test]
fn artifact_audit_reads_a_catalog_lock_without_flat_gradle_properties() -> eyre::Result<()> {
    let fixture = TestDir::new("catalog-artifact-audit");
    let minecraft_dir = fixture.path.join("platform/minecraft");
    fs::create_dir_all(&minecraft_dir)?;
    fs::write(minecraft_dir.join("projections.json"), b"{}")?;
    let target = WorktreeTarget::from_parts(
        BranchName::from("main"),
        WorktreePath::from(fixture.path.clone()),
    )?;
    let options = ArtifactAuditOptions {
        app_home: AppHome(fixture.path.join("app")),
        cache_home: CacheHome(fixture.path.join("cache")),
        branch: BranchQuery::parse("main")?,
        report_json: None,
        require_portable_artifacts: false,
        error_action: ErrorAction::Bail,
        parallelism: Parallelism::Sequential,
    };
    let audit = || audit_artifacts_for_target(&options, &target, &CancellationToken::new());
    let missing = audit()?.report;
    assert_eq!(
        missing.issues[0].kind,
        ArtifactAuditIssueKind::LockfileMissing
    );
    write_test_artifact_lockfile(
        &minecraft_dir.join("sfm-toolchain.lock.json"),
        &fixture.path.join("cache").join("minecraft-toolchain"),
        vec![],
        vec![],
    );
    assert!(audit()?.report.passed);
    Ok(())
}

#[test]
fn artifact_audit_reader_accepts_checked_in_schema_v4_lockfile() {
    let lockfile_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/sample-v4-sfm-toolchain.lock.json");
    let lockfile = read_optional_artifact_lockfile(&lockfile_path, None)
        .expect("schema-v4 lockfile should parse")
        .expect("checked-in lockfile should exist");
    assert_eq!(lockfile.minecraft_version, "1.19.2");
    assert!(
        read_optional_artifact_lockfile(&lockfile_path, Some("1.20"))
            .unwrap_err()
            .to_string()
            .contains("this plan is for 1.20")
    );

    assert_eq!(
        lockfile.schema_version,
        crate::toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION
    );
    assert!(
        lockfile
            .artifacts
            .iter()
            .any(|artifact| artifact.coordinate.as_deref()
                == Some("org.facet:teamy-vox-java:0.10.0-rc.7"))
    );
}

#[test]
fn artifact_audit_warns_or_fails_for_explicit_sources() {
    let test_dir = TestDir::new("artifact-audit-explicit-source");
    let minecraft_dir = test_dir
        .path
        .join("worktree")
        .join("platform")
        .join("minecraft");
    let common_cache = test_dir.path.join("sfm-cache").join("minecraft-toolchain");
    let cache_path = common_cache
        .join("maven")
        .join("mekanism")
        .join("Mekanism")
        .join("26.1.2-10.8.0.86")
        .join("Mekanism-26.1.2-10.8.0.86.jar");
    let source_path = test_dir
        .path
        .join("Mekanism")
        .join("build")
        .join("libs")
        .join("Mekanism-26.1.2-10.8.0.86.jar");
    fs::create_dir_all(cache_path.parent().expect("artifact should have parent"))
        .expect("artifact parent should be created");
    fs::create_dir_all(source_path.parent().expect("source should have parent"))
        .expect("source parent should be created");
    fs::write(&cache_path, b"mekanism artifact").expect("artifact should be written");
    fs::write(&source_path, b"mekanism artifact").expect("source should be written");
    let hash = ContentHash::from_path(&cache_path, ContentHashAlgorithm::Blake3)
        .expect("artifact should hash");
    let lockfile_path = minecraft_dir.join("sfm-toolchain.lock.json");
    fs::create_dir_all(&minecraft_dir).expect("minecraft dir should be created");
    write_test_artifact_lockfile(
        &lockfile_path,
        &common_cache,
        vec![ArtifactLockEntry {
            coordinate: Some("mekanism:Mekanism:26.1.2-10.8.0.86".to_string()),
            source: ArtifactSource::ExplicitSource,
            repository: Some("explicit-artifact-source".to_string()),
            url: None,
            cache_path: PathBuf::from("$sfm-cache")
                .join("maven/mekanism/Mekanism/26.1.2-10.8.0.86/Mekanism-26.1.2-10.8.0.86.jar"),
            original_path: Some(source_path),
            source_relative_path: None,
            source_git: None,
            source_build: None,
            hash,
            weak: None,
        }],
        Vec::new(),
    );

    let normal_report = audit_artifact_lockfile(
        &lockfile_path,
        &minecraft_dir,
        &common_cache,
        Some("1.19.2"),
        false,
        &CancellationToken::new(),
    )
    .expect("normal artifact audit should run");
    assert!(normal_report.passed);
    assert!(!normal_report.fresh_slate_portable);
    assert_eq!(normal_report.verified_artifacts, 3);
    assert_eq!(normal_report.error_count, 0);
    assert_eq!(normal_report.non_portable_artifacts, 1);
    assert!(
        normal_report.issues.iter().any(|issue| {
            issue.kind == ArtifactAuditIssueKind::NonPortableProvenance
                && issue.severity == ArtifactAuditSeverity::Warning
        }),
        "{:?}",
        normal_report.issues
    );

    let strict_report = audit_artifact_lockfile(
        &lockfile_path,
        &minecraft_dir,
        &common_cache,
        Some("1.19.2"),
        true,
        &CancellationToken::new(),
    )
    .expect("strict artifact audit should run");
    assert!(!strict_report.passed);
    assert_eq!(strict_report.error_count, 1);
    assert!(
        strict_report.issues.iter().any(|issue| {
            issue.kind == ArtifactAuditIssueKind::NonPortableProvenance
                && issue.severity == ArtifactAuditSeverity::Error
        }),
        "{:?}",
        strict_report.issues
    );
}

#[test]
fn explicit_jar_paths_can_be_compared_without_flat_properties() -> eyre::Result<()> {
    let checkout = tempfile::tempdir()?;
    let gradle = checkout.path().join("gradle.jar");
    let rust = checkout.path().join("rust.jar");
    let paths = super::resolve_compare_paths(checkout.path(), Some(&gradle), Some(&rust))?;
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

#[test]
fn facet_json_parses_mojang_version_config_shape() {
    let manifest: MojangVersionManifest = facet_json::from_str(
        r#"{"versions":[{"id":"1.19.2","url":"https://example.test/1.19.2.json"}]}"#,
    )
    .expect("manifest should parse");
    assert_eq!(manifest.versions[0].id, "1.19.2");

    let version_json: MinecraftVersionJson = facet_json::from_str(
            r#"{
                "downloads": {
                    "client": {"url": "https://example.test/client.jar"},
                    "server": {"url": "https://example.test/server.jar"},
                    "client_mappings": {"url": "https://example.test/client.txt"},
                    "server_mappings": {"url": "https://example.test/server.txt"}
                },
                "assetIndex": {"id": "1.19", "url": "https://example.test/assets.json", "sha1": "0000000000000000000000000000000000000000", "size": 1},
                "libraries": [{"downloads": {"artifact": {"url": "https://example.test/lib.jar", "path": "g/a/1/a.jar"}}}]
            }"#,
        )
        .expect("version json should parse");
    assert_eq!(version_json.libraries.len(), 1);
    let libraries_root = Path::new("D:/sfm-cache/minecraft-toolchain/minecraft/libraries");
    let libraries = minecraft_library_jars_from_version_json(libraries_root, &version_json)
        .expect("supported platform policy");
    assert_eq!(libraries.len(), 1);
    assert_eq!(
        libraries[0].path,
        PathBuf::from("D:/sfm-cache/minecraft-toolchain/minecraft/libraries/g/a/1/a.jar")
    );
    assert_eq!(version_json.asset_index.expect("asset index").id, "1.19");
}

#[test]
fn facet_json_parses_forge_userdev_config_shapes() {
    let forge: ForgeUserdevConfig = facet_json::from_str(
        r#"{
                "spec": 1,
                "mcp": "de.oceanlabs.mcp:mcp_config:1.19.2@zip",
                "binpatcher": {"version": "net.minecraftforge:binarypatcher:1"},
                "patchesOriginalPrefix": "a/",
                "patchesModifiedPrefix": "b/",
                "ats": ["ats/accesstransformer.cfg"],
                "sass": ["sas.cfg"],
                "modules": ["g:module:1"],
                "libraries": ["g:lib:1"],
                "runs": {
                    "client": {
                        "main": "cpw.mods.bootstraplauncher.BootstrapLauncher",
                        "args": ["--launchTarget", "forgeclientuserdev"],
                        "jvmArgs": ["-Dexample=true"],
                        "env": {"MOD_CLASSES": "{source_roots}"},
                        "props": {"mixin.env.remapRefMap": "true"}
                    }
                }
            }"#,
    )
    .expect("forge userdev config should parse");
    assert_eq!(forge.runs["client"].jvm_args, vec!["-Dexample=true"]);
    assert_eq!(
        forge.ats.expect("ats should parse").into_vec(),
        vec!["ats/accesstransformer.cfg".to_string()]
    );

    let neoforge: ForgeUserdevConfig = facet_json::from_str(
        r#"{
                "spec": 2,
                "mcp": "net.neoforged:neoform:1.20.2-20231019.002635@zip",
                "ats": "ats/",
                "sass": "sas.cfg",
                "sources": "net.neoforged:neoforge:20.2.86:sources",
                "universal": "net.neoforged:neoforge:20.2.86:universal"
            }"#,
    )
    .expect("neoforge userdev config should parse scalar lists");
    assert_eq!(
        neoforge.ats.expect("ats should parse").into_vec(),
        vec!["ats/".to_string()]
    );
    assert_eq!(
        neoforge.sass.expect("sass should parse").into_vec(),
        vec!["sas.cfg".to_string()]
    );

    let neoforge_runs: ForgeUserdevConfig = facet_json::from_str(
        r#"{
                "runs": {
                    "clientData": {
                        "main": "net.neoforged.fml.startup.DataClient",
                        "args": ["--assetIndex", "{asset_index}"]
                    }
                }
            }"#,
    )
    .expect("neoforge clientData run config should parse");
    assert_eq!(
        neoforge_runs.runs[RunKind::Data.userdev_names()[1]].main,
        "net.neoforged.fml.startup.DataClient"
    );
    assert_eq!(RunKind::Data.userdev_names(), &["data", "clientData"]);
}

#[test]
fn facet_json_parses_mcp_config_shape() {
    let mcp: McpConfigJson = facet_json::from_str(
            r#"{
                "data": {"mappings": "config/joined.tsrg", "inject": "config/inject/", "patches": {"joined": "patches/joined/"}},
                "steps": {"joined": [{"type": "downloadManifest"}, {"name": "extractServer", "type": "bundleExtractJar"}]},
                "functions": {"rename": {"version": "net.minecraftforge:ForgeAutoRenamingTool:0.1.22:all", "args": ["--input", "{input}"], "jvmargs": []}},
                "libraries": {"joined": ["g:lib:1"]}
            }"#,
        )
        .expect("mcp config should parse");
    assert_eq!(mcp.steps.joined[1].name.as_deref(), Some("extractServer"));
    assert_eq!(mcp.functions.len(), 1);
    assert_eq!(
        mcp.functions["rename"].version.as_deref(),
        Some("net.minecraftforge:ForgeAutoRenamingTool:0.1.22:all")
    );
}

#[test]
fn facet_json_parses_parchment_config_shape() {
    let parchment: ParchmentData = facet_json::from_str(
            r#"{"classes":[{"name":"net/minecraft/Test","methods":[{"name":"run","descriptor":"()V","parameters":[{"index":1,"name":"level"}]}]}]}"#,
        )
        .expect("parchment should parse");
    assert_eq!(parchment.classes[0].methods[0].parameters[0].name, "level");
}

#[test]
fn datagen_launch_uses_only_bundled_library_dependency_configurations() {
    assert_eq!(run_dependency_configurations(RunKind::Data), &["jarJar"]);
    assert!(
        !run_dependency_configurations(RunKind::Data)
            .iter()
            .any(|configuration| matches!(*configuration, "implementation" | "runtimeOnly"))
    );
    assert!(
        run_dependency_configurations(RunKind::Client)
            .iter()
            .any(|configuration| configuration == &"runtimeOnly")
    );
}

#[test]
fn datagen_dependency_selection_requires_explicit_include_policy() {
    use crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3;

    assert!(!super::dependency_selected_for_run(
        "implementation",
        DataRunPolicyV3::Exclude,
        RunKind::Data
    ));
    assert!(super::dependency_selected_for_run(
        "implementation",
        DataRunPolicyV3::Include,
        RunKind::Data
    ));
    assert!(!super::dependency_selected_for_run(
        "testImplementation",
        DataRunPolicyV3::Include,
        RunKind::Data
    ));
    assert!(super::dependency_selected_for_run(
        "runtimeOnly",
        DataRunPolicyV3::Exclude,
        RunKind::Client
    ));
}

#[test]
fn minecraft_library_selection_uses_only_current_version_json() {
    let version_json: MinecraftVersionJson = facet_json::from_str(
        r#"{
            "downloads": {
                "client": {"url": "https://example.test/client.jar"},
                "server": {"url": "https://example.test/server.jar"}
            },
            "libraries": [
                {
                    "downloads": {
                        "artifact": {
                            "url": "https://example.test/guava-32.jar",
                            "path": "com/google/guava/guava/32.1.2-jre/guava-32.1.2-jre.jar",
                            "sha1": "1111111111111111111111111111111111111111"
                        }
                    }
                },
                {
                    "downloads": {
                        "artifact": {
                            "url": "https://example.test/authlib-7.jar",
                            "path": "com/mojang/authlib/7.0.63/authlib-7.0.63.jar",
                            "sha1": "2222222222222222222222222222222222222222"
                        }
                    }
                }
            ]
        }"#,
    )
    .expect("version json should parse");
    let libraries_root = Path::new("D:/sfm-cache/minecraft-toolchain/minecraft/libraries");
    let libraries = minecraft_library_jars_from_version_json(libraries_root, &version_json)
        .expect("supported platform policy");
    let paths = libraries
        .iter()
        .map(|library| library.path.clone())
        .collect::<Vec<_>>();

    assert_eq!(
        paths,
        vec![
            PathBuf::from(
                "D:/sfm-cache/minecraft-toolchain/minecraft/libraries/com/google/guava/guava/32.1.2-jre/guava-32.1.2-jre.jar"
            ),
            PathBuf::from(
                "D:/sfm-cache/minecraft-toolchain/minecraft/libraries/com/mojang/authlib/7.0.63/authlib-7.0.63.jar"
            ),
        ]
    );
    assert!(
        paths
            .iter()
            .all(|path| { !path.to_string_lossy().contains("com/mojang/authlib/6.0.54") })
    );
    assert!(paths.iter().all(|path| {
        !path
            .to_string_lossy()
            .contains("com/google/guava/failureaccess/1.0.1")
    }));
    assert_eq!(
        libraries[0].sha1,
        Some(legacy_sha1_hash("1111111111111111111111111111111111111111"))
    );
}

fn minimal_artifact() -> ArtifactPlan {
    ArtifactPlan {
        id: ArtifactId::from("artifact"),
        coordinate: Some("g:a:1".to_string()),
        repository: Some("Forge".to_string()),
        url: Some("https://example.test/a.jar".to_string()),
        cache_path: PathBuf::from("a.jar"),
        sha1: Some(ContentHash::from_bytes(
            b"abc123",
            ContentHashAlgorithm::Blake3,
        )),
        downloaded: true,
        required_for: ArtifactPurpose::from("test"),
        provenance: minimal_provenance(),
    }
}

fn minimal_provenance() -> ArtifactProvenance {
    ArtifactProvenance {
        schema_version: 1,
        source: ArtifactSource::RemoteMaven,
        coordinate: Some("g:a:1".to_string()),
        repository: Some("Forge".to_string()),
        url: Some("https://example.test/a.jar".to_string()),
        original_path: None,
        source_relative_path: None,
        source_git: None,
        source_build: None,
        hash: ContentHash::from_bytes(b"abc123", ContentHashAlgorithm::Blake3),
    }
}

#[test]
fn named_compile_preserves_complete_legacy_build_plan_wire() {
    let encoded = facet_json::to_string_pretty(&minimal_plan_for_paths())
        .expect("existing complete plan must serialize");
    assert_eq!(encoded.len(), 4279);
    assert_eq!(
        crate::source_projection::provenance::sha256(encoded.as_bytes()),
        "sha256:14106f776a5ca86f609d735fea05e3d2c4236136957d711ad9cf93c95a0a1f33"
    );
}

#[test]
fn main_compilation_cache_reuses_complete_outputs_and_rejects_missing_class() -> eyre::Result<()> {
    let temporary = tempfile::tempdir()?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan.minecraft_dir.join("build/sfm-toolchain");
    let classes = plan.cache_dir.join("project/classes");
    let required_class = super::required_main_class_output(&classes);
    let refmap = plan.cache_dir.join("project/resources/sfm.refmap.json");
    let state = plan.cache_dir.join("project/javac-main.inputs.sha1");
    fs::create_dir_all(required_class.parent().unwrap())?;
    fs::create_dir_all(refmap.parent().unwrap())?;
    fs::write(&required_class, b"compiled SFM class")?;
    fs::write(classes.join("Other.class"), b"another compiled class")?;
    fs::write(&refmap, b"{}")?;
    fs::write(&state, b"matching-inputs")?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    assert!(super::main_compilation_cache_matches(
        &context,
        &state,
        "matching-inputs",
        &classes,
        &refmap,
    )?);
    fs::remove_file(&required_class)?;
    assert!(classes.join("Other.class").is_file());
    assert!(!super::main_compilation_cache_matches(
        &context,
        &state,
        "matching-inputs",
        &classes,
        &refmap,
    )?);
    Ok(())
}

#[test]
fn main_compilation_cache_rejects_changed_inputs_missing_refmap_and_refresh() -> eyre::Result<()> {
    let temporary = tempfile::tempdir()?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan.minecraft_dir.join("build/sfm-toolchain");
    let classes = plan.cache_dir.join("project/classes");
    let required_class = super::required_main_class_output(&classes);
    let refmap = plan.cache_dir.join("project/resources/sfm.refmap.json");
    let state = plan.cache_dir.join("project/javac-main.inputs.sha1");
    fs::create_dir_all(required_class.parent().unwrap())?;
    fs::create_dir_all(refmap.parent().unwrap())?;
    fs::write(&required_class, b"compiled SFM class")?;
    fs::write(&refmap, b"{}")?;
    fs::write(&state, b"matching-inputs")?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    assert!(!super::main_compilation_cache_matches(
        &context,
        &state,
        "changed-inputs",
        &classes,
        &refmap,
    )?);
    fs::remove_file(&refmap)?;
    assert!(!super::main_compilation_cache_matches(
        &context,
        &state,
        "matching-inputs",
        &classes,
        &refmap,
    )?);
    fs::write(&refmap, b"{}")?;
    plan.refresh = true;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    assert!(!super::main_compilation_cache_matches(
        &context,
        &state,
        "matching-inputs",
        &classes,
        &refmap,
    )?);
    Ok(())
}

#[test]
fn strict_compilation_fingerprint_uses_bound_bytes_and_selected_jvm_image() -> eyre::Result<()> {
    let temporary = tempfile::tempdir()?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan.minecraft_dir.join("build/sfm-toolchain");
    fs::create_dir_all(&plan.cache_dir)?;
    let first = plan.cache_dir.join("first.jar");
    let second = plan.cache_dir.join("second.jar");
    fs::write(&first, b"selected dependency")?;
    fs::write(&second, b"selected dependency")?;
    // Isolated hashing context: a synthetic identity never authorizes a JVM.
    let mut context = ExecutionContext::new(&plan, CancellationToken::new())?;
    context.verify_compilation_outputs = true;
    context.compiler_image_identity = Some("synthetic-image-a".to_owned());
    context.held_neoform_compile_jar = Some(&first);
    let a = super::input_fingerprint(&context, "javac-main", std::slice::from_ref(&first), &[])?;
    context.held_neoform_compile_jar = Some(&second);
    let b = super::input_fingerprint(&context, "javac-main", std::slice::from_ref(&second), &[])?;
    assert_eq!(
        a, b,
        "Invocation path alone must not rebuild identical dependencies"
    );
    context.compiler_image_identity = Some("synthetic-image-b".to_owned());
    assert_ne!(
        a,
        super::input_fingerprint(&context, "javac-main", std::slice::from_ref(&second), &[])?
    );
    context.compiler_image_identity = Some("synthetic-image-a".to_owned());
    fs::write(&second, b"changed! dependency")?;
    assert_ne!(
        a,
        super::input_fingerprint(&context, "javac-main", std::slice::from_ref(&second), &[])?
    );
    Ok(())
}

#[test]
fn strict_main_cache_checks_outputs_before_reusing_historical_dependencies() -> eyre::Result<()> {
    let temporary = tempfile::tempdir()?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan.minecraft_dir.join("build/sfm-toolchain");
    let classes = plan.cache_dir.join("project/classes");
    let required = super::required_main_class_output(&classes);
    let resources = plan.cache_dir.join("project/resources");
    let refmap = resources.join("sfm.refmap.json");
    let state = plan.cache_dir.join("project/main.inputs.sha1");
    fs::create_dir_all(required.parent().unwrap())?;
    fs::create_dir_all(&resources)?;
    fs::write(&required, b"compiled bytes")?;
    fs::write(&refmap, b"{}")?;
    let roots = [
        ("classes", classes.as_path()),
        ("resources", resources.as_path()),
    ];
    super::project_compilation_cache::record(&plan.cache_dir, &state, "inputs", &roots, || Ok(()))?;
    let mut context = ExecutionContext::new(&plan, CancellationToken::new())?;
    context.verify_compilation_outputs = true;
    context.compiler_image_identity = Some("synthetic-image-no-execution".to_owned());
    let allowed = super::project_java_cache_reuse_allowed(&context)?;
    assert_eq!(
        super::main_compilation_cache_matches(&context, &state, "inputs", &classes, &refmap)?,
        allowed
    );
    fs::write(&required, b"corrupt! bytes")?;
    assert!(!super::main_compilation_cache_matches(
        &context, &state, "inputs", &classes, &refmap
    )?);
    context.compiler_image_identity = None;
    assert!(!super::project_java_cache_reuse_allowed(&context)?);
    Ok(())
}

pub(super) fn minimal_plan_for_paths() -> BuildPlan {
    let artifact = minimal_artifact();
    BuildPlan {
        host: Default::default(),
        java_trust: Default::default(),
        schema_version: 1,
        mode: "plan".to_string(),
        branch_name: Some(BranchName::from("1.19.2")),
        minecraft_version: MinecraftVersion::parse("1.19.2").expect("version should parse"),
        worktree_path: Some(PathBuf::from("D:/Repos/Minecraft/SFM/repos2/1.19.2")),
        minecraft_dir: PathBuf::from("D:/Repos/Minecraft/SFM/repos2/1.19.2/platform/minecraft"),
        gradle_output_jar: PathBuf::from("build/libs/sfm.jar"),
        rust_output_jar: PathBuf::from("build/libs/sfm-rust.jar"),
        output_name: None,
        reuse_named_candidate: false,
        cache_dir: PathBuf::from(
            "D:/Repos/Minecraft/SFM/repos2/1.19.2/platform/minecraft/build/sfm-toolchain",
        ),
        derived_cache_root: None,
        cache_owner: None,
        pinned_sdk: None,
        common_cache_dir: PathBuf::from("D:/sfm-cache/minecraft-toolchain"),
        state_dir: PathBuf::from("build/sfm-toolchain/state"),
        maven_cache_dir: PathBuf::from("D:/sfm-cache/minecraft-toolchain/maven"),
        minecraft_cache_dir: PathBuf::from("D:/sfm-cache/minecraft-toolchain/minecraft"),
        minecraft_version_cache_dir: PathBuf::from(
            "D:/sfm-cache/minecraft-toolchain/minecraft/versions/1.19.2",
        ),
        minecraft_assets_dir: PathBuf::from("D:/sfm-cache/minecraft-toolchain/minecraft/assets"),
        minecraft_libraries_dir: PathBuf::from(
            "D:/sfm-cache/minecraft-toolchain/minecraft/libraries",
        ),
        lockfile_path: PathBuf::from("sfm-toolchain.lock.json"),
        lockfile: None,
        java: JavaPlan {
            executable: PathBuf::from("java"),
            home: None,
            version_output: "openjdk version \"17\"".to_string(),
            major_version: 17,
            selection: "legacy-discovery".to_string(),
            pin_url: None,
            pin_sha512: None,
            pin_spec_identity: None,
            execution_identity: None,
            java_trust_sha256: None,
        },
        java_release: 17,
        refresh: false,
        rebuild_shared_mcp: false,
        allow_local_artifact_cache: false,
        artifact_sources: Vec::new(),
        properties: BTreeMap::new(),
        repositories: Vec::new(),
        loader_toolchain: LoaderToolchainPlan {
            kind: LoaderToolchainKind::ForgeGradleForge,
            base_coordinate: "net.minecraftforge:forge:1.19.2-43.4.0".to_string(),
            userdev_coordinate: "net.minecraftforge:forge:1.19.2-43.4.0:userdev".to_string(),
            sources_coordinate: None,
            universal_coordinate: None,
        },
        artifacts: vec![artifact.clone()],
        minecraft: MinecraftPlan {
            version_manifest: Some(artifact.clone()),
            version_json: artifact,
            client_jar_url: "https://example.test/client.jar".to_string(),
            server_jar_url: "https://example.test/server.jar".to_string(),
            client_mappings_url: None,
            server_mappings_url: None,
            libraries_count: 0,
            authenticated_inputs: None,
        },
        forge_userdev: None,
        mcp_config: None,
        dependencies: Vec::new(),
        graph: Vec::new(),
        artifact_portability: ArtifactPortabilityAudit::default(),
        warnings: Vec::new(),
        catalog_project: None,
        identity: BuildProjectIdentity::Worktree {
            branch: BranchName::from("1.19.2"),
            root: PathBuf::from("D:/Repos/Minecraft/SFM/repos2/1.19.2"),
        },
    }
}

fn test_build_options(parallelism: Parallelism) -> BuildOptions {
    BuildOptions {
        host: Default::default(),
        java_trust: Default::default(),
        app_home: AppHome(PathBuf::from("test-app-home")),
        cache_home: Some(CacheHome(PathBuf::from("test-cache"))),
        selection: super::super::BuildSelection::Worktree(BranchQuery::default()),
        cache_root: None,
        refresh: false,
        skip_source_checks: false,
        explain_rebuild: false,
        plan_json: None,
        output_name: None,
        java_home: None,
        dry_run: true,
        allow_local_artifact_cache: false,
        artifact_sources: Vec::new(),
        require_portable_artifacts: false,
        error_action: ErrorAction::Bail,
        parallelism,
        wait_for_build_lock: false,
        mode: BuildMode::Plan,
    }
}

fn test_worktree_target(branch: &str, path: &str) -> WorktreeTarget {
    WorktreeTarget {
        branch: BranchName::from(branch),
        worktree_path: WorktreePath::from(PathBuf::from(path)),
        core: true,
        mc_version: Some(MinecraftVersion::parse(branch).expect("test branch should be version")),
    }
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
            gradle_sha1: Some(ContentHash::from_bytes(b"1", ContentHashAlgorithm::Blake3)),
            rust_sha1: Some(ContentHash::from_bytes(b"1", ContentHashAlgorithm::Blake3)),
        },
    }
}

fn write_test_artifact_lockfile(
    path: &Path,
    common_cache: &Path,
    artifacts: Vec<ArtifactLockEntry>,
    _dependencies: Vec<DependencyLockEntry>,
) {
    use crate::toolchain_lockfile_schema::version::v3;
    use crate::toolchain_lockfile_schema::version::v4;

    let mc_path = common_cache.join("minecraft/versions/1.19.2/version.json");
    let loader_path = common_cache.join("maven/net/minecraftforge/forge/1.19.2-43.4.0/forge-1.19.2-43.4.0-userdev.jar");
    fs::create_dir_all(mc_path.parent().expect("mc parent")).expect("mc dir");
    fs::create_dir_all(loader_path.parent().expect("loader parent")).expect("loader dir");
    fs::write(&mc_path, b"{}").expect("mc file");
    fs::write(&loader_path, b"forge").expect("loader file");
    let mc_hash = ContentHash::from_bytes(b"{}", ContentHashAlgorithm::Blake3);
    let loader_hash = ContentHash::from_bytes(b"forge", ContentHashAlgorithm::Blake3);

    let mut lock_artifacts = vec![
        v3::ArtifactV3 {
            id: "mc-version".to_owned(),
            owner: Some(v3::ArtifactOwnerV3 {
                dependency_id: "minecraft".to_owned(),
                component_id: "main".to_owned(),
            }),
            purposes: vec![v3::ArtifactPurposeV3::Build],
            coordinate: None,
            repository_id: None,
            url: Some("https://piston-meta.mojang.com/1.19.2.json".to_owned()),
            hash: mc_hash,
            cache_path: PathBuf::from("$sfm-cache/minecraft/versions/1.19.2/version.json"),
            provenance: v3::ArtifactProvenanceV3::RemoteHttp,
            source_git: None,
            source_build: None,
            weak: None,
        },
        v3::ArtifactV3 {
            id: "forge-userdev".to_owned(),
            owner: Some(v3::ArtifactOwnerV3 {
                dependency_id: "forge".to_owned(),
                component_id: "userdev".to_owned(),
            }),
            purposes: vec![v3::ArtifactPurposeV3::Build],
            coordinate: Some("net.minecraftforge:forge:1.19.2-43.4.0:userdev".to_owned()),
            repository_id: Some("test-repo".to_owned()),
            url: Some("https://example.test/forge-1.19.2-43.4.0-userdev.jar".to_owned()),
            hash: loader_hash,
            cache_path: PathBuf::from(
                "$sfm-cache/maven/net/minecraftforge/forge/1.19.2-43.4.0/forge-1.19.2-43.4.0-userdev.jar",
            ),
            provenance: v3::ArtifactProvenanceV3::RemoteMaven,
            source_git: None,
            source_build: None,
            weak: None,
        },
    ];
    for (index, entry) in artifacts.into_iter().enumerate() {
        let provenance = match entry.source {
            ArtifactSource::RemoteMaven => v3::ArtifactProvenanceV3::RemoteMaven,
            ArtifactSource::RemoteHttp => v3::ArtifactProvenanceV3::RemoteHttp,
            ArtifactSource::SourceBuild => v3::ArtifactProvenanceV3::SourceBuild,
            _ => v3::ArtifactProvenanceV3::ToolchainGenerated,
        };
        lock_artifacts.push(v3::ArtifactV3 {
            id: format!("test-artifact-{index}"),
            owner: None,
            purposes: vec![v3::ArtifactPurposeV3::Toolchain],
            coordinate: entry.coordinate,
            repository_id: matches!(provenance, v3::ArtifactProvenanceV3::RemoteMaven)
                .then(|| "test-repo".to_owned()),
            url: entry.url,
            hash: entry.hash,
            cache_path: entry.cache_path,
            provenance,
            source_git: entry.source_git,
            source_build: entry.source_build,
            weak: entry.weak.map(|weak| v3::WeakArtifactValidationV3 {
                metadata_path: weak.metadata_path,
                mod_id: weak.mod_id,
                version: weak.version,
            }),
        });
    }
    let lockfile = v4::ArtifactLockfileV4 {
        schema_version: 4,
        platform: v3::PlatformV3 {
            minecraft_dependency: "minecraft".to_owned(),
            loader_dependency: "forge".to_owned(),
        },
        policy: v3::LockfilePolicyV3 {
            allow_local_artifact_cache: false,
        },
        neoform: None,
        repositories: vec![v3::RepositoryV3 {
            id: "test-repo".to_owned(),
            url: "https://example.test/".to_owned(),
        }],
        jdk_pins: None,
        features: Vec::new(),
        profiles: vec![
            v4::ProfileV4 {
                id: "gradle".to_owned(),
                features: Vec::new(),
            },
            v4::ProfileV4 {
                id: "rust-toolchain".to_owned(),
                features: Vec::new(),
            },
        ],
        dependencies: vec![
            v3::DependencyV3 {
                id: "minecraft".to_owned(),
                kind: v3::DependencyKindV3::Minecraft,
                role: v3::DependencyRoleV3::Platform,
                display_name: None,
                project_url: None,
                notes: None,
                components: vec![v3::DependencyComponentV3 {
                    id: "main".to_owned(),
                    declaration: v3::ComponentDeclarationV3 {
                        acquisition: v3::ComponentAcquisitionV3::Toolchain(
                            v3::ToolchainAcquisitionV3 {
                                kind: v3::ToolchainComponentKindV3::Minecraft,
                                requested_version: "1.19.2".to_owned(),
                            },
                        ),
                        scopes: vec![v3::DependencyScopeV3::Compile],
                        bundle: None,
                        artifact_treatment: v3::ArtifactTreatmentV3::Plain,
                        data_run_policy: v3::DataRunPolicyV3::Include,
                    },
                    derived_checks: v3::ComponentDerivedChecksV3 {
                        artifact_id: "mc-version".to_owned(),
                        resolved_coordinate: None,
                        expected_hash: mc_hash,
                        cache_path: PathBuf::from(
                            "$sfm-cache/minecraft/versions/1.19.2/version.json",
                        ),
                    },
                    source_providers: Vec::new(),
                }],
            },
            v3::DependencyV3 {
                id: "forge".to_owned(),
                kind: v3::DependencyKindV3::Loader,
                role: v3::DependencyRoleV3::Platform,
                display_name: None,
                project_url: None,
                notes: None,
                components: vec![v3::DependencyComponentV3 {
                    id: "userdev".to_owned(),
                    declaration: v3::ComponentDeclarationV3 {
                        acquisition: v3::ComponentAcquisitionV3::Toolchain(
                            v3::ToolchainAcquisitionV3 {
                                kind: v3::ToolchainComponentKindV3::Loader,
                                requested_version: "1.19.2-43.4.0".to_owned(),
                            },
                        ),
                        scopes: vec![v3::DependencyScopeV3::Compile],
                        bundle: None,
                        artifact_treatment: v3::ArtifactTreatmentV3::Plain,
                        data_run_policy: v3::DataRunPolicyV3::Include,
                    },
                    derived_checks: v3::ComponentDerivedChecksV3 {
                        artifact_id: "forge-userdev".to_owned(),
                        resolved_coordinate: Some(
                            "net.minecraftforge:forge:1.19.2-43.4.0:userdev".to_owned(),
                        ),
                        expected_hash: loader_hash,
                        cache_path: PathBuf::from(
                            "$sfm-cache/maven/net/minecraftforge/forge/1.19.2-43.4.0/forge-1.19.2-43.4.0-userdev.jar",
                        ),
                    },
                    source_providers: Vec::new(),
                }],
            },
        ],
        artifacts: lock_artifacts,
    };
    fs::write(
        path,
        lockfile
            .to_canonical_json()
            .expect("schema-4 test lockfile should serialize"),
    )
    .expect("lockfile should be written");
}

fn serve_http_bodies(bodies: Vec<Vec<u8>>) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("test server should bind");
    let url = format!(
        "http://{}/artifact.jar",
        listener
            .local_addr()
            .expect("test server should have local address")
    );
    let handle = thread::spawn(move || {
        for body in bodies {
            let (mut stream, _) = listener.accept().expect("test server should accept");
            let mut request_buffer = [0_u8; 1024];
            let _ = stream.read(&mut request_buffer);
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .expect("test server should write headers");
            stream
                .write_all(&body)
                .expect("test server should write body");
        }
    });
    (url, handle)
}

fn matching_siblings(path: &Path, kind: &str) -> Vec<PathBuf> {
    let parent = path.parent().expect("path should have parent");
    let file_name = path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .expect("path should have filename");
    let prefix = format!("{file_name}.{kind}.");
    let mut paths = fs::read_dir(parent)
        .expect("parent should read")
        .map(|entry| entry.expect("entry should read").path())
        .filter(|entry_path| {
            entry_path
                .file_name()
                .and_then(std::ffi::OsStr::to_str)
                .is_some_and(|name| name.starts_with(&prefix))
        })
        .collect::<Vec<_>>();
    paths.sort();
    paths
}

fn test_cancellation_token() -> CancellationToken {
    CancellationToken::new()
}

fn run_git<const N: usize>(repo: &Path, args: [&str; N]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("git command should start");
    assert!(
        output.status.success(),
        "git command failed: {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn git_stdout_test<const N: usize>(repo: &Path, args: [&str; N]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("git command should start");
    assert!(
        output.status.success(),
        "git command failed: {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("git stdout should be utf8")
        .trim()
        .to_string()
}

#[test]
fn producer_pinned_gradle_direct_invocation_refuses_before_checkout() {
    let fixture = tempfile::tempdir().unwrap();
    let checkout = fixture.path().join("checkout");
    let repository = fixture.path().join("repository");
    let mut environment = BTreeMap::new();
    environment.insert(
        crate::jar_build::source_build_receipt::RECEIPT_KEY.to_owned(),
        "a".repeat(64),
    );
    let build = SourceBuildProvenance {
        build_system: SourceBuildSystem::GradleWrapper,
        tasks: vec!["jar".to_owned()],
        environment,
        output_path: PathBuf::from("build/libs/output.jar"),
    };
    let error = super::materialize_gradle_wrapper_source_build(
        &Default::default(),
        &CancellationToken::new(),
        "https://example.invalid/producer.git",
        &"a".repeat(40),
        &build,
        &checkout,
        &repository,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("sealed external-read runner"), "{error}");
    assert!(!checkout.exists());
    assert!(!repository.exists());
}

#[cfg(windows)]
#[test]
fn verified_gradle_runner_uses_owned_offline_inputs_and_retains_stage() -> eyre::Result<()> {
    let staged = crate::jar_build::source_build_external_inputs::staged_for_runner_test()?;
    let project = staged.project_root().to_path_buf();
    let gradle_home = staged.gradle_home().to_path_buf();
    let fixture = tempfile::tempdir()?;
    let gradle = fixture.path().join("fake-gradle.bat");
    let java_home = fixture.path().join("jdk");
    std::fs::create_dir(&java_home)?;
    std::fs::write(
        &gradle,
        b"@echo off\r\necho %* > invocation-args.txt\r\necho %GRADLE_USER_HOME% > invocation-home.txt\r\necho %JAVA_HOME% > invocation-java.txt\r\necho %BUILD_NUMBER% > invocation-build.txt\r\nif defined SFM_PRODUCER_RECEIPT_SHA256 > invocation-receipt.txt echo set\r\nmkdir build\\libs 2>NUL\r\n> build\\libs\\output.jar echo synthetic output\r\n",
    )?;
    let mut environment = BTreeMap::new();
    environment.insert(
        crate::jar_build::source_build_receipt::RECEIPT_KEY.to_owned(),
        "a".repeat(64),
    );
    environment.insert(
        crate::jar_build::source_build_receipt::EXTERNAL_INPUTS_KEY.to_owned(),
        "b".repeat(64),
    );
    environment.insert("BUILD_NUMBER".to_owned(), "86".to_owned());
    let build = SourceBuildProvenance {
        build_system: SourceBuildSystem::GradleWrapper,
        tasks: vec!["jar".to_owned(), "apiJar".to_owned()],
        environment,
        output_path: PathBuf::from("build/libs/output.jar"),
    };
    let tools = super::VerifiedProducerToolchain {
        gradle_executable: gradle,
        java_home: java_home.clone(),
    };
    let staged = super::run_verified_gradle_source_build(
        &Default::default(),
        &CancellationToken::new(),
        &build,
        staged,
        &tools,
    )?;
    let args = std::fs::read_to_string(project.join("invocation-args.txt"))?;
    assert!(args.contains("--no-daemon"));
    assert!(args.contains("--offline --dependency-verification strict"));
    assert!(args.contains("jar apiJar"));
    assert_eq!(
        std::fs::read_to_string(project.join("invocation-home.txt"))?.trim(),
        gradle_home.to_string_lossy()
    );
    assert_eq!(
        std::fs::read_to_string(project.join("invocation-java.txt"))?.trim(),
        java_home.to_string_lossy()
    );
    assert_eq!(
        std::fs::read_to_string(project.join("invocation-build.txt"))?.trim(),
        "86"
    );
    assert!(!project.join("invocation-receipt.txt").exists());
    assert!(project.join("gradle/verification-metadata.xml").is_file());
    let artifact = std::fs::read(project.join("build/libs/output.jar"))?;
    assert!(artifact.starts_with(b"synthetic output"));
    drop(staged);
    assert!(!project.exists());
    assert!(!gradle_home.exists());
    Ok(())
}

#[cfg(windows)]
#[test]
fn verified_gradle_runner_refuses_unlisted_environment_before_spawn() -> eyre::Result<()> {
    let staged = crate::jar_build::source_build_external_inputs::staged_for_runner_test()?;
    let project = staged.project_root().to_path_buf();
    let fixture = tempfile::tempdir()?;
    let gradle = fixture.path().join("fake-gradle.bat");
    let java_home = fixture.path().join("jdk");
    std::fs::create_dir(&java_home)?;
    std::fs::write(&gradle, b"@echo off\r\necho ran > unexpectedly-ran.txt\r\n")?;
    let mut environment = BTreeMap::new();
    environment.insert(
        crate::jar_build::source_build_receipt::RECEIPT_KEY.to_owned(),
        "a".repeat(64),
    );
    environment.insert(
        crate::jar_build::source_build_receipt::EXTERNAL_INPUTS_KEY.to_owned(),
        "b".repeat(64),
    );
    environment.insert("GRADLE_USER_HOME".to_owned(), "untrusted".to_owned());
    let build = SourceBuildProvenance {
        build_system: SourceBuildSystem::GradleWrapper,
        tasks: vec!["jar".to_owned()],
        environment,
        output_path: PathBuf::from("build/libs/output.jar"),
    };
    let tools = super::VerifiedProducerToolchain {
        gradle_executable: gradle,
        java_home,
    };
    let result = super::run_verified_gradle_source_build(
        &Default::default(),
        &CancellationToken::new(),
        &build,
        staged,
        &tools,
    );
    assert!(
        result
            .err()
            .expect("unexpected environment must be rejected")
            .to_string()
            .contains("unexpected environment")
    );
    assert!(!project.join("unexpectedly-ran.txt").exists());
    Ok(())
}

fn write_fake_gradle_wrapper(source_root: &Path, output_path: &Path) {
    let output_parent = output_path
        .parent()
        .expect("fake output should have parent")
        .to_string_lossy()
        .replace('/', "\\");
    let output_path_windows = output_path.to_string_lossy().replace('/', "\\");
    fs::write(
        source_root.join("gradlew.bat"),
        format!(
            "@echo off\r\nmkdir \"{output_parent}\" 2>NUL\r\n> \"{output_path_windows}\" echo source build artifact\r\n"
        ),
    )
    .expect("fake Windows Gradle wrapper should be written");

    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;

        let output_parent = output_path
            .parent()
            .expect("fake output should have parent")
            .display()
            .to_string();
        let output_path_unix = output_path.display().to_string();
        let wrapper = source_root.join("gradlew");
        fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\nmkdir -p \"{output_parent}\"\nprintf 'source build artifact\\n' > \"{output_path_unix}\"\n"
            ),
        )
        .expect("fake Unix Gradle wrapper should be written");
        let mut permissions = fs::metadata(&wrapper)
            .expect("fake Unix wrapper should stat")
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&wrapper, permissions).expect("fake Unix wrapper should be executable");
    }
}

#[cfg(windows)]
#[test]
fn cache_reset_accepts_long_child_of_short_cache_without_prefix_mismatch() {
    use std::os::windows::ffi::OsStrExt as _;

    let temporary = tempfile::tempdir().unwrap();
    let mut cache = dunce::canonicalize(temporary.path()).unwrap().join("cache");
    while cache.as_os_str().encode_wide().count() < 210 {
        cache = cache.join("cache-root-segment");
    }
    fs::create_dir_all(&cache).unwrap();
    assert!(cache.as_os_str().encode_wide().count() < 260);
    let mut output = cache.join("project/generated-src/antlr/main");
    while output.as_os_str().encode_wide().count() < 300 {
        output = output.join("generated-source-segment");
    }
    fs::create_dir_all(&output).unwrap();
    let stale = output.join("stale.txt");
    fs::write(&stale, "owned generated output").unwrap();
    assert_ne!(
        super::canonicalize_lenient(&cache)
            .unwrap()
            .components()
            .next(),
        super::canonicalize_lenient(&output)
            .unwrap()
            .components()
            .next(),
    );
    super::reset_cache_directory(&cache, &output).unwrap();
    assert!(output.is_dir());
    assert!(!stale.exists());
    let missing = output.join("not-created-yet");
    super::reset_cache_directory(&cache, &missing).unwrap();
    assert!(missing.is_dir());
}

#[test]
fn project_java_collection_includes_parsers_from_identity_scoped_antlr_output() {
    let temporary = tempfile::tempdir().unwrap();
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan
        .minecraft_dir
        .join("build/sfm-toolchain/native-project")
        .join("5b2aed170c7de82c9d5614d915454edc9e0aa3fe5dc0ae89586fa9e08a1db80f");
    let generated = plan
        .cache_dir
        .join("project/generated-src/antlr/main/ca/teamdman/langs");
    let declared = plan.minecraft_dir.join("src/main/java/UsesParser.java");
    fs::create_dir_all(declared.parent().unwrap()).unwrap();
    fs::create_dir_all(&generated).unwrap();
    fs::write(&declared, "import ca.teamdman.langs.SFMLLexer;\n").unwrap();
    let parser = generated.join("SFMLLexer.java");
    fs::write(&parser, "package ca.teamdman.langs;\n").unwrap();
    fs::write(generated.join("SFML.tokens"), "tokens are not Java\n").unwrap();
    let context = ExecutionContext::new(&plan, CancellationToken::new()).unwrap();
    let sources = super::collect_project_java_sources(&context, &generated).unwrap();
    assert!(sources.contains(&declared));
    assert!(sources.contains(&parser), "actual ANTLR output was omitted");
    assert_eq!(sources.len(), 2);
    let argfile = plan.cache_dir.join("project/javac-main.args");
    super::write_javac_argfile(
        &context,
        &argfile,
        &[],
        &sources,
        &plan.cache_dir.join("project/classes"),
    )
    .unwrap();
    let arguments = fs::read_to_string(argfile).unwrap();
    let parser_argument = super::escape_argfile_arg(parser.display().to_string());
    assert_eq!(
        arguments
            .lines()
            .filter(|line| *line == parser_argument)
            .count(),
        1,
        "the generated parser must reach javac exactly once",
    );
}

#[test]
fn project_java_collection_preserves_legacy_antlr_output() {
    let temporary = tempfile::tempdir().unwrap();
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan.minecraft_dir.join("build/sfm-toolchain");
    let generated = plan
        .cache_dir
        .join("project/generated-src/antlr/main/ca/teamdman/langs");
    fs::create_dir_all(&generated).unwrap();
    let parser = generated.join("SFMLParser.java");
    fs::write(&parser, "package ca.teamdman.langs;\n").unwrap();
    let context = ExecutionContext::new(&plan, CancellationToken::new()).unwrap();
    assert_eq!(
        super::collect_project_java_sources(&context, &generated).unwrap(),
        vec![parser],
    );
}

#[test]
fn legacy_source_exclusions_keep_existing_file_and_fingerprint_semantics() {
    let temporary = tempfile::tempdir().unwrap();
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    let exclusions = plan
        .minecraft_dir
        .join("gradle/source-excludes/1.19.2/datagen-java.txt");
    fs::create_dir_all(exclusions.parent().unwrap()).unwrap();
    fs::write(
        &exclusions,
        "# existing legacy configuration\nLegacy.java\n",
    )
    .unwrap();
    let context = ExecutionContext::new(&plan, CancellationToken::new()).unwrap();
    assert_eq!(
        super::read_source_excludes(&context, "datagen").unwrap(),
        vec!["Legacy.java"],
    );
    assert_eq!(
        super::source_exclusion_fingerprint_path(&context, "datagen").unwrap(),
        Some(exclusions),
    );
    assert!(
        super::read_source_excludes(&context, "gametest")
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        super::source_exclusion_fingerprint_path(&context, "gametest").unwrap(),
        None,
    );
}

#[test]
fn project_java_collection_ignores_stale_legacy_parsers_and_preserves_declared_excludes() {
    let temporary = tempfile::tempdir().unwrap();
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan
        .minecraft_dir
        .join("build/sfm-toolchain/native-project/owned-identity");
    let generated = plan
        .cache_dir
        .join("project/generated-src/antlr/main/ca/teamdman/langs");
    let stale_root = plan
        .minecraft_dir
        .join("build/sfm-toolchain/project/generated-src/antlr/main/ca/teamdman/langs");
    let declared_root = plan.minecraft_dir.join("src/main/java");
    let excludes = plan
        .minecraft_dir
        .join("gradle/source-excludes/main-java.txt");
    for directory in [
        &generated,
        &stale_root,
        &declared_root,
        excludes.parent().unwrap(),
    ] {
        fs::create_dir_all(directory).unwrap();
    }
    let parser = generated.join("SFMLLexer.java");
    fs::write(&parser, "package ca.teamdman.langs;\n").unwrap();
    fs::write(stale_root.join("StaleParser.java"), "obsolete parser\n").unwrap();
    fs::write(declared_root.join("Excluded.java"), "excluded source\n").unwrap();
    fs::write(&excludes, "Excluded.java\nSFMLLexer.java\n").unwrap();
    let context = ExecutionContext::new(&plan, CancellationToken::new()).unwrap();
    assert_eq!(
        super::collect_project_java_sources(&context, &generated).unwrap(),
        vec![parser],
        "declared exclusions must not exclude generated parsers or import stale outputs",
    );
}

#[test]
#[ignore = "Requires explicit paths to an existing native project and its real ANTLR outputs; no JVM is launched"]
fn project_java_collection_replays_actual_native_antlr_outputs() {
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = PathBuf::from(
        std::env::var_os("SFM_TEST_NATIVE_MINECRAFT_ROOT").expect("explicit Minecraft root"),
    );
    let generated = PathBuf::from(
        std::env::var_os("SFM_TEST_NATIVE_GENERATED_ROOT").expect("explicit ANTLR output root"),
    );
    assert!(plan.minecraft_dir.is_absolute());
    assert!(generated.is_absolute());
    assert!(
        generated.starts_with(
            plan.minecraft_dir
                .join("build/sfm-toolchain/native-project")
        )
    );
    let context = ExecutionContext::new(&plan, CancellationToken::new()).unwrap();
    let parsers = super::collect_java_sources_under(&context, &generated).unwrap();
    assert_eq!(parsers.len(), 12, "actual failing ANTLR output membership");
    for parser in &parsers {
        assert!(
            fs::read_to_string(parser)
                .unwrap()
                .contains("package ca.teamdman.langs;")
        );
    }
    let sources = super::collect_project_java_sources(&context, &generated).unwrap();
    for parser in parsers {
        assert!(
            sources.contains(&parser),
            "missing real parser: {}",
            parser.display()
        );
    }
}

#[test]
fn cache_reset_refuses_external_existing_and_missing_targets() {
    let temporary = tempfile::tempdir().unwrap();
    let cache = temporary.path().join("cache");
    let outside = temporary.path().join("cache-neighbour");
    fs::create_dir_all(&cache).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let sentinel = outside.join("keep.txt");
    fs::write(&sentinel, "not owned by this cache").unwrap();
    assert!(super::reset_cache_directory(&cache, &outside).is_err());
    assert!(super::reset_cache_directory(&cache, &cache.join("../cache-neighbour")).is_err());
    assert!(super::reset_cache_directory(&cache, &outside.join("missing")).is_err());
    assert_eq!(
        fs::read_to_string(sentinel).unwrap(),
        "not owned by this cache"
    );
    assert!(!outside.join("missing").exists());
}

#[cfg(unix)]
#[test]
fn cache_reset_refuses_outward_directory_symlinks() {
    let temporary = tempfile::tempdir().unwrap();
    let cache = temporary.path().join("cache");
    let outside = temporary.path().join("outside");
    fs::create_dir_all(&cache).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let sentinel = outside.join("keep.txt");
    fs::write(&sentinel, "external data").unwrap();
    let link = cache.join("alias");
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    assert!(super::reset_cache_directory(&cache, &link).is_err());
    assert!(super::reset_cache_directory(&cache, &link.join("missing")).is_err());
    assert_eq!(fs::read_to_string(sentinel).unwrap(), "external data");
}

struct TestDir {
    path: PathBuf,
    _dir: tempfile::TempDir,
}

impl TestDir {
    fn new(name: &str) -> Self {
        let dir = tempfile::Builder::new()
            .prefix(&format!("sfm-jar-build-engine-tests-{name}-"))
            .tempdir()
            .expect("test dir should be created");
        let path = dir.path().to_path_buf();
        Self { path, _dir: dir }
    }
}
// Catalog release packaging regressions use the actual checked project handles.
// These fixture tests launch no Java/native tool.

fn catalog_release_packaging_properties(target: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("minecraft_version".to_owned(), target.to_owned()),
        ("mod_version".to_owned(), "4.34.0".to_owned()),
        ("mod_id".to_owned(), "sfm".to_owned()),
        ("mod_authors".to_owned(), "TeamDman".to_owned()),
    ])
}

fn catalog_release_packaging_fixture_plan(
    target: &str,
    environment: &str,
) -> eyre::Result<(
    crate::source_projection::catalog_owned_project::test_fixture::Fixture,
    BuildPlan,
)> {
    use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
    use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;
    use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
    let mut fixture = Fixture::new_for_target(target);
    let slot = SUPPORTED_TARGETS
        .iter()
        .position(|(candidate, _)| *candidate == target)
        .ok_or_else(|| eyre::eyre!("unknown target {target}"))?;
    fixture.set_project_file_for(
        target,
        "sfm-toolchain.lock.json",
        "sfm-toolchain.lock.json",
        crate::source_projection::core_release_project_role_fixtures::projected_test_lock(target, 4),
        false,
    )?;
    // Ordinary source resources belong to core/src discovery, never project_files.
    let owned_grammar = fixture
        .repository()
        .join(crate::source_projection::core_inputs::CORE_ROOT)
        .join("src/main/resources/assets/sfm/grammar/already-owned.g4");
    fs::create_dir_all(owned_grammar.parent().unwrap())?;
    fs::write(
        owned_grammar,
        b"this is an explicitly owned ordinary resource, not synthesized grammar\n",
    )?;
    let key = Fixture::key(slot, environment);
    fixture.publish(&key);
    let project = fixture.collect(&key)?.check_current()?;
    let identity = prepare_catalog_identity(project, NATIVE_DEPENDENCY_PROFILE)?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = identity.minecraft_dir();
    plan.cache_dir = plan
        .minecraft_dir
        .join("build/sfm-toolchain/packaging-fixture");
    plan.worktree_path = None;
    plan.branch_name = None;
    plan.schema_version = 2;
    plan.minecraft_version = MinecraftVersion::parse(target)?;
    plan.properties = catalog_release_packaging_properties(target);
    plan.catalog_project = identity.catalog_target().map(|t| t.receipt.clone());
    plan.identity = identity;
    Ok((fixture, plan))
}

fn catalog_release_packaging_resource_context(plan: &BuildPlan) -> ExecutionContext<'_> {
    // Isolated resource-helper test only: no SDK discovery or external launch.
    // The production packaging policy still validates the genuine frozen
    // project handle, exact recipe/tool and current authored/generated inputs.
    // This context is not used by execute_build or any process/Resolver API.
    ExecutionContext {
        plan,
        forbidden_input_roots: Vec::new(),
        cancellation_token: CancellationToken::new(),
        minecraft_libraries_cache: std::sync::Mutex::new(None),
        #[cfg(windows)]
        held_forge_dev_jar_path: std::sync::Mutex::new(None),
        #[cfg(windows)]
        held_shared_preparation: std::sync::Mutex::new(Vec::new()),
        #[cfg(any(windows, target_os = "linux"))]
        forge_sdk_image: std::sync::Mutex::new(None),
        #[cfg(target_os = "linux")]
        linux_forge: std::sync::Mutex::new(super::linux_forge_cache::State::default()),
        selected_dependency_remaps: std::sync::Mutex::new(None),
        held_neoform_compile_jar: None,
        immutable_neoform_profile: false,
        verify_compilation_outputs: false,
        compiler_image_identity: None,
        #[cfg(target_os = "linux")]
        held_linux_prepared: None,
        #[cfg(target_os = "linux")]
        held_linux_dependencies: None,
        #[cfg(any(windows, target_os = "linux"))]
        compiler_image: None,
    }
}

#[test]
fn catalog_release_packaging_rejects_two_sources_for_one_owned_resource() -> eyre::Result<()> {
    use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
    use crate::source_projection::core_inputs::CORE_ROOT;
    use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
    let mut fixture = Fixture::new_for_target("1.20");
    let slot = SUPPORTED_TARGETS
        .iter()
        .position(|(candidate, _)| *candidate == "1.20")
        .unwrap();
    let output = "src/main/resources/assets/sfm/grammar/already-owned.g4";
    let bytes = b"ordinary owned grammar resource\n";
    fixture.set_project_file_for("1.20", output, output, bytes, false)?;
    let key = Fixture::key(slot, "release");
    assert_eq!(
        fixture.collect(&key)?.artifacts()[output].output_bytes,
        bytes
    );
    let conflicting = format!("{{% project_file_path_if targets.mc_1_20 '{output}' %}}\n");
    fs::write(
        fixture
            .repository()
            .join(CORE_ROOT)
            .join("duplicate-grammar.g4"),
        conflicting,
    )?;
    assert!(fixture.collect(&key).is_err());
    Ok(())
}

#[test]
fn catalog_release_packaging_four_exact_titles_use_checked_metadata_not_key_names()
-> eyre::Result<()> {
    for (target, title) in [
        ("1.19.2", "sfm-1.19.2"),
        ("1.19.4", "sfm-1.19.4"),
        ("1.20", "sfm-1.20"),
        ("1.20.1", "sfm-1.20.1"),
    ] {
        let (_fixture, plan) = catalog_release_packaging_fixture_plan(target, "release")?;
        let context = catalog_release_packaging_resource_context(&plan);
        let project = plan.catalog_project().unwrap();
        assert!(
            project
                .receipt()
                .projection_key
                .starts_with("published/nested/slot-")
        );
        let policy = super::checked_catalog_release_packaging_policy(&plan)?.unwrap();
        assert_eq!(policy.implementation_title, title);
        assert!(!super::stage_synthesized_antlr_grammar_resources(Some(
            policy
        )));
        let manifest = super::build_project_manifest(&context)?;
        assert!(manifest.contains(&format!("Implementation-Title: {title}\r\n")));
        assert!(manifest.contains("Implementation-Version: 4.34.0\r\n"));
        assert!(manifest.contains("MixinConfigs: sfm.mixins.json\r\n"));
        assert!(manifest.ends_with("\r\n\r\n"));
    }
    Ok(())
}

#[test]
fn catalog_release_packaging_direct_stage_omits_only_extra_raw_grammar_and_keeps_owned_roots()
-> eyre::Result<()> {
    for target in ["1.19.2", "1.19.4", "1.20", "1.20.1"] {
        let (_fixture, plan) = catalog_release_packaging_fixture_plan(target, "release")?;
        let context = catalog_release_packaging_resource_context(&plan);
        let javac = plan.cache_dir.join("project/resources");
        fs::create_dir_all(&javac)?;
        fs::write(
            javac.join("sfm.refmap.json"),
            b"{\"fixture\":\"processor output\"}\n",
        )?;
        let output = plan.cache_dir.join("project/staged-resources");
        super::stage_project_resources(&context, &output, &javac)?;
        assert_eq!(fs::read(output.join("fixture.bin"))?, [0, 255, 13, 10]);
        assert_eq!(
            fs::read(output.join("fixture.json"))?,
            b"{\"fixture\":true}\n"
        );
        assert_eq!(
            fs::read(output.join("sfm.refmap.json"))?,
            b"{\"fixture\":\"processor output\"}\n",
        );
        assert_eq!(
            fs::read(output.join("assets/sfm/grammar/already-owned.g4"))?,
            b"this is an explicitly owned ordinary resource, not synthesized grammar\n",
        );
        assert!(
            !output
                .join("assets/sfm/grammar/fixture/fixture.g4")
                .exists()
        );
        assert_eq!(
            fs::read(plan.minecraft_dir.join("src/main/antlr/fixture/Fixture.g4"))?,
            b"grammar Fixture; value: EOF;\n",
        );
    }
    Ok(())
}

#[test]
fn catalog_release_packaging_direct_development_jar_writes_exact_title_and_resource_payloads()
-> eyre::Result<()> {
    let (_fixture, plan) = catalog_release_packaging_fixture_plan("1.20", "release")?;
    let context = catalog_release_packaging_resource_context(&plan);
    let classes = plan.cache_dir.join("project/classes");
    let resources = plan.cache_dir.join("project/resources");
    fs::create_dir_all(&classes)?;
    fs::create_dir_all(&resources)?;
    fs::write(
        classes.join("Example.class"),
        b"literal test class entry, not a compiled producer",
    )?;
    fs::write(resources.join("owned-resource.bin"), [0, 255, 13, 10])?;
    let output = plan.cache_dir.join("project/dev.jar");
    super::write_project_development_jar(&context, &classes, &resources, &output)?;
    let mut archive = zip::ZipArchive::new(fs::File::open(&output)?)?;
    assert_eq!(archive.len(), 3);
    let mut manifest = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("META-INF/MANIFEST.MF")?, &mut manifest)?;
    assert!(manifest.contains("Implementation-Title: sfm-1.20\r\n"));
    let mut resource = Vec::new();
    std::io::Read::read_to_end(&mut archive.by_name("owned-resource.bin")?, &mut resource)?;
    assert_eq!(resource, [0, 255, 13, 10]);
    // Packaging fixture payloads do not authenticate class/map/processor producers.
    Ok(())
}

#[test]
fn catalog_release_packaging_named_development_retains_default_title_and_grammar()
-> eyre::Result<()> {
    for target in ["1.19.2", "1.19.4", "1.20", "1.20.1"] {
        let (_fixture, plan) = catalog_release_packaging_fixture_plan(target, "dev")?;
        let context = catalog_release_packaging_resource_context(&plan);
        assert!(super::checked_catalog_release_packaging_policy(&plan)?.is_none());
        assert_eq!(
            super::project_manifest_implementation_title(&context)?,
            "sfm"
        );
        assert!(super::stage_synthesized_antlr_grammar_resources(None));
        let output = plan.cache_dir.join("project/staged-resources");
        super::stage_project_resources(&context, &output, &plan.cache_dir.join("empty-javac"))?;
        assert_eq!(
            fs::read(output.join("assets/sfm/grammar/fixture/fixture.g4"))?,
            b"grammar Fixture; value: EOF;\n",
        );
        assert!(super::build_project_manifest(&context)?.contains("Implementation-Title: sfm\r\n"));
    }
    Ok(())
}

#[test]
fn catalog_release_packaging_legacy_preserves_title_fallback_and_grammar_staging()
-> eyre::Result<()> {
    let temporary = tempfile::tempdir()?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan.minecraft_dir.join("build/sfm-toolchain");
    plan.worktree_path = Some(temporary.path().join("legacy-custom-name"));
    plan.properties = catalog_release_packaging_properties("1.19.2");
    let grammar = plan.minecraft_dir.join("src/main/antlr/Mixed/Case.g4");
    fs::create_dir_all(grammar.parent().unwrap())?;
    fs::write(&grammar, b"literal original legacy staging bytes\n")?;
    let context = catalog_release_packaging_resource_context(&plan);
    assert!(super::checked_catalog_release_packaging_policy(&plan)?.is_none());
    assert_eq!(
        super::project_manifest_implementation_title(&context)?,
        "sfm-legacy-custom-name"
    );
    let output = plan.cache_dir.join("project/staged-resources");
    super::stage_project_resources(&context, &output, &plan.cache_dir.join("empty-javac"))?;
    assert_eq!(
        fs::read(output.join("assets/sfm/grammar/mixed/case.g4"))?,
        b"literal original legacy staging bytes\n"
    );
    assert!(
        super::build_project_manifest(&context)?
            .contains("Implementation-Title: sfm-legacy-custom-name\r\n")
    );
    Ok(())
}

#[test]
fn catalog_release_packaging_ten_legacy_manifest_titles_and_loader_attributes_remain_original()
-> eyre::Result<()> {
    for (target, actual, title, neo_gradle) in [
        ("1.19.2", "1.19.2", "sfm-1.19.2", false),
        ("1.19.4", "1.19.4", "sfm-1.19.4", false),
        ("1.20", "1.20", "sfm-1.20", false),
        ("1.20.1", "1.20.1", "sfm-1.20.1", false),
        ("1.20.2", "1.20.2", "sfm-1.20.2", true),
        ("1.20.3", "1.20.3", "sfm-1.20.3", true),
        ("1.20.4", "1.20.4", "sfm-1.20.4", true),
        ("1.21.0", "1.21", "sfm-1.21.0", true),
        ("1.21.1", "1.21.1", "sfm-1.21.1", true),
        ("26.1.2", "26.1.2", "sfm-26.1.2", true),
    ] {
        let mut plan = minimal_plan_for_paths();
        plan.worktree_path = Some(PathBuf::from("example/current-checkout").join(target));
        plan.minecraft_version = MinecraftVersion::parse(actual)?;
        plan.properties = catalog_release_packaging_properties(actual);
        plan.loader_toolchain.kind = if neo_gradle {
            LoaderToolchainKind::NeoGradleUserdev
        } else if target == "1.20.1" {
            LoaderToolchainKind::ForgeGradleNeoForgeGroup
        } else {
            LoaderToolchainKind::ForgeGradleForge
        };
        let context = catalog_release_packaging_resource_context(&plan);
        assert!(super::checked_catalog_release_packaging_policy(&plan)?.is_none());
        assert_eq!(
            super::project_manifest_implementation_title(&context)?,
            title
        );
        let manifest = super::build_project_manifest(&context)?;
        assert!(manifest.contains(&format!("Implementation-Title: {title}\r\n")));
        assert_eq!(
            manifest.contains("MixinConfigs: sfm.mixins.json\r\n"),
            !neo_gradle
        );
    }
    Ok(())
}

#[test]
fn catalog_release_packaging_receipt_and_property_mismatches_refuse() -> eyre::Result<()> {
    let (_fixture, mut plan) = catalog_release_packaging_fixture_plan("1.20", "release")?;
    for (key, bad) in [("minecraft_version", "1.20.1"), ("mod_version", "4.34.1")] {
        let original = plan.properties.clone();
        plan.properties.insert(key.to_owned(), bad.to_owned());
        assert!(super::checked_catalog_release_packaging_policy(&plan).is_err());
        plan.properties.remove(key);
        assert!(super::checked_catalog_release_packaging_policy(&plan).is_err());
        plan.properties = original;
    }
    plan.minecraft_version = MinecraftVersion::parse("1.20.1")?;
    assert!(super::checked_catalog_release_packaging_policy(&plan).is_err());
    Ok(())
}

#[test]
fn catalog_release_packaging_refuses_before_stage_reset_or_development_jar_creation()
-> eyre::Result<()> {
    let (_fixture, mut plan) = catalog_release_packaging_fixture_plan("1.20", "release")?;
    plan.properties
        .insert("mod_version".to_owned(), "4.34.1".to_owned());
    let output = plan.cache_dir.join("project/staged-resources");
    fs::create_dir_all(&output)?;
    fs::write(
        output.join("retained.bin"),
        b"older test-only staging evidence",
    )?;
    let classes = plan.cache_dir.join("project/classes");
    let resources = plan.cache_dir.join("project/resources");
    let jar = plan.cache_dir.join("project/dev.jar");
    let context = catalog_release_packaging_resource_context(&plan);
    assert!(super::stage_project_resources(&context, &output, &resources).is_err());
    assert_eq!(
        fs::read(output.join("retained.bin"))?,
        b"older test-only staging evidence"
    );
    assert!(super::write_project_development_jar(&context, &classes, &resources, &jar).is_err());
    assert!(!jar.exists());
    assert!(!classes.exists() && !resources.exists());
    Ok(())
}

#[test]
fn catalog_release_packaging_stale_real_owned_input_refuses_before_output_reset() -> eyre::Result<()>
{
    let (_fixture, plan) = catalog_release_packaging_fixture_plan("1.20", "release")?;
    let output = plan.cache_dir.join("project/staged-resources");
    fs::create_dir_all(&output)?;
    fs::write(
        output.join("retained.bin"),
        b"retain prior test-only evidence",
    )?;
    fs::write(
        plan.minecraft_dir.join("src/main/resources/fixture.bin"),
        b"changed owned resource",
    )?;
    let context = catalog_release_packaging_resource_context(&plan);
    assert!(
        super::stage_project_resources(&context, &output, &plan.cache_dir.join("empty-javac"))
            .is_err()
    );
    assert_eq!(
        fs::read(output.join("retained.bin"))?,
        b"retain prior test-only evidence"
    );
    Ok(())
}

#[test]
fn frozen_cache_marker_relocates_either_separator_without_changing_other_paths() {
    let root = Path::new("project");
    let cache = Path::new("cache");
    for value in [
        "$sfm-cache/maven/g/a.jar",
        "$sfm-cache\\maven\\g\\a.jar",
        "$sfm-cache/maven\\g/a.jar",
    ] {
        assert_eq!(
            super::resolve_locked_artifact_path(Path::new(value), root, cache),
            cache.join("maven/g/a.jar")
        );
    }
    assert_eq!(
        super::resolve_locked_artifact_path(Path::new("relative.jar"), root, cache),
        root.join("relative.jar")
    );
    let absolute = std::env::current_dir().unwrap().join("artifact.jar");
    assert_eq!(
        super::resolve_locked_artifact_path(&absolute, root, cache),
        absolute
    );
}

#[test]
fn runtime_pom_traversal_retains_loader_managed_mods_and_requires_plain_library_metadata()
-> eyre::Result<()> {
    use crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
    let fixture = tempfile::tempdir()?;
    let resolver = Resolver::new(
        fixture.path().join("maven"),
        Vec::new(),
        false,
        false,
        Vec::new(),
        None,
        None,
        CancellationToken::new(),
    )?;
    for configuration in [
        "implementation",
        "runtimeOnly",
        "gametestImplementation",
        "gametestRuntimeOnly",
    ] {
        let mut root = DependencyPlan {
            configuration: configuration.to_owned(),
            bundle: None,
            artifact_treatment: ArtifactTreatmentV3::LoaderManagedMod,
            data_run_policy:
                crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3::Exclude,
            notation: "org.appliedenergistics:guideme:21.1.1".to_owned(),
            resolved_notation: "org.appliedenergistics:guideme:21.1.1".to_owned(),
            source: DependencySource::Maven,
            cache_path: fixture.path().join("guideme.jar"),
            url: None,
            dynamic_version: false,
        };
        let planned =
            super::add_transitive_runtime_dependency_plans(&resolver, vec![root.clone()])?;
        assert_eq!(planned.len(), 1);
        assert_eq!(planned[0].resolved_notation, root.resolved_notation);
        assert_eq!(planned[0].cache_path, root.cache_path);
        assert_eq!(
            planned[0].artifact_treatment,
            ArtifactTreatmentV3::LoaderManagedMod
        );
        root.artifact_treatment = ArtifactTreatmentV3::Plain;
        let error = super::add_transitive_runtime_dependency_plans(&resolver, vec![root])
            .expect_err("plain library without metadata must fail");
        assert!(
            error.to_string().contains(
                "offline Maven metadata missing: org.appliedenergistics:guideme:21.1.1@pom"
            ),
            "{error:?}"
        );
    }
    assert!(
        !fixture.path().join("maven").exists(),
        "closure selection must not acquire or manufacture metadata"
    );
    Ok(())
}

#[test]
fn real_prepared_run_dry_run_never_builds_or_publishes_or_claims_runtime_data() -> eyre::Result<()>
{
    assert_prepared_run_is_plan_only(false)
}

#[test]
fn real_prepared_projection_run_dry_run_never_builds_or_publishes_or_claims_runtime_data()
-> eyre::Result<()> {
    assert_prepared_run_is_plan_only(true)
}

fn assert_prepared_run_is_plan_only(projection_route: bool) -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let minecraft = dunce::canonicalize(fixture.path())?;
    let cache = minecraft.join("build/sfm-toolchain/native-project/dry-run-fixture");
    fs::create_dir_all(cache.join("state"))?;
    let latest = cache.join("state/latest-successful-build.json");
    fs::write(&latest, b"unchanged previous successful receipt")?;
    let data = minecraft.join("build/sfm-runtime/slots/1/run");
    fs::create_dir_all(data.join("saves/world"))?;
    fs::write(data.join("options.txt"), b"retained options")?;
    fs::write(
        data.join("saves/world/session.lock"),
        b"retained native world lock",
    )?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = minecraft.clone();
    plan.cache_dir = cache.clone();
    plan.state_dir = cache.join("state");
    let mut options = test_build_options(Parallelism::Sequential);
    options.mode = BuildMode::Build;
    options.dry_run = true;
    // A late dry-run branch would fail at this producer lock before any external
    // compiler could be launched, making this a safe real-orchestration fixture.
    let _producer = ArtifactLock::acquire(build_cache_lock_path(&plan), "held fixture producer")?;
    let run_options = RunOptions::default();
    let cancellation = CancellationToken::new();
    if projection_route {
        let result = super::execute_prepared_projection_operation(
            &options,
            "fixture/1.19.2",
            super::ProjectionOperation::Run(RunKind::Client, &run_options),
            &cancellation,
            plan,
        )?;
        assert!(result.is_some());
    } else {
        super::execute_prepared_run_target(
            &options,
            RunKind::Client,
            &run_options,
            plan,
            &cancellation,
        )?;
    }
    assert_eq!(fs::read(&latest)?, b"unchanged previous successful receipt");
    assert!(!cache.join("project").exists());
    assert!(!cache.join("build-snapshots").exists());
    assert!(
        !minecraft
            .join("build/sfm-runtime/slots/1/.sfm-owners")
            .exists()
    );
    assert!(
        !minecraft
            .join("build/sfm-runtime/slots/1/launches")
            .exists()
    );
    assert_eq!(fs::read(data.join("options.txt"))?, b"retained options");
    assert_eq!(
        fs::read(data.join("saves/world/session.lock"))?,
        b"retained native world lock"
    );
    Ok(())
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Two live-session sentinel fixture covers copy ownership, producer release and retained user data together."
)]
fn runtime_launch_inputs_are_owned_before_producer_release_and_survive_next_build()
-> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let plan = launch_input_fixture_plan(&root)?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    let inputs = [
        "run/forge-dev.jar",
        "run/neoforge.jar",
        "run/client-extra.jar",
        "dependencies/copied.jar",
        "run/mcp-mappings/fields.csv",
        "project/run-refmap-remap.srg",
        "run/natives/example.dll",
    ];
    let data = root.join("build/sfm-runtime/slots/1/run");
    fs::create_dir_all(data.join("saves/world"))?;
    fs::write(data.join("options.txt"), b"retained options")?;
    fs::write(data.join("saves/world/session.lock"), b"native world lock")?;
    let control = root.join("control-cli.exe");
    fs::write(&control, b"first control executable")?;
    let mut first_capture = BTreeMap::new();
    for number in 1..=2 {
        let mut producer = Some(ArtifactLock::acquire(
            build_cache_lock_path(&plan),
            "fixture producer",
        )?);
        for relative in inputs {
            let path = plan.cache_dir.join(relative);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, format!("build {number}: {relative}"))?;
        }
        if number == 2 {
            fs::write(&control, b"second control executable")?;
        }
        let session = root.join(format!(
            "build/sfm-runtime/slots/{number}/launches/session-{number}"
        ));
        fs::create_dir_all(session.join("mod"))?;
        fs::write(
            session.join("mod/classes.sentinel"),
            b"successful mod snapshot",
        )?;
        let mut captured = BTreeMap::new();
        let mut budget = (0, 0);
        let mappings = plan.cache_dir.join("run/mcp-mappings");
        let owned = super::capture_mutable_launch_input(
            &context,
            &session,
            &mappings,
            &mut captured,
            false,
            &mut budget,
        )?;
        assert!(owned.is_dir());
        let captured_control = super::capture_mutable_launch_input(
            &context,
            &session,
            &control,
            &mut captured,
            true,
            &mut budget,
        )?;
        assert!(captured_control.starts_with(&session));
        let mut args = vec![
            format!(
                "-cp={}",
                inputs[..4]
                    .iter()
                    .map(|name| plan.cache_dir.join(name).display().to_string())
                    .collect::<Vec<_>>()
                    .join(if cfg!(windows) { ";" } else { ":" })
            ),
            format!(
                "-Dmixin.env.refMapRemappingFile={}",
                plan.cache_dir.join(inputs[5]).display()
            ),
            format!(
                "-Djava.library.path={}",
                plan.cache_dir.join("run/natives").display()
            ),
        ];
        let mut env = BTreeMap::from([
            ("MAPPINGS".to_owned(), mappings.display().to_string()),
            (
                "LD_LIBRARY_PATH".to_owned(),
                plan.cache_dir.join("run/natives").display().to_string(),
            ),
        ]);
        super::rewrite_owned_launch_values(
            &context,
            &session,
            &mut args,
            &mut env,
            &mut captured,
            &mut budget,
        )?;
        assert!(
            args.iter()
                .chain(env.values())
                .all(|value| !value.contains(&plan.cache_dir.display().to_string()))
        );
        super::release_launch_preparation_lock(
            RunKind::Client,
            &RunOptions::default(),
            &mut producer,
        );
        assert!(producer.is_none());
        // A new compile producer can own the same cache while this session's
        // inputs and persistent game data are still in use.
        let concurrent = ArtifactLock::try_acquire(build_cache_lock_path(&plan), "next build")?;
        assert!(concurrent.is_some());
        drop(concurrent);
        if number == 1 {
            first_capture = captured;
        } else {
            assert_eq!(fs::read(captured_control)?, b"second control executable");
            assert_eq!(
                fs::read(owned.join("fields.csv"))?,
                b"build 2: run/mcp-mappings/fields.csv"
            );
        }
        assert_eq!(
            fs::read(session.join("mod/classes.sentinel"))?,
            b"successful mod snapshot"
        );
    }
    for (source, owned) in &first_capture {
        if source.is_dir() {
            assert_eq!(
                fs::read(owned.join(if source.ends_with("natives") {
                    "example.dll"
                } else {
                    "fields.csv"
                }))?,
                if source.ends_with("natives") {
                    b"build 1: run/natives/example.dll".as_slice()
                } else {
                    b"build 1: run/mcp-mappings/fields.csv".as_slice()
                }
            );
        } else if source == &control {
            assert_eq!(fs::read(owned)?, b"first control executable");
        } else {
            let relative = source
                .strip_prefix(&plan.cache_dir)?
                .to_string_lossy()
                .replace('\\', "/");
            assert_eq!(fs::read(owned)?, format!("build 1: {relative}").as_bytes());
        }
    }
    assert_eq!(fs::read(data.join("options.txt"))?, b"retained options");
    assert_eq!(
        fs::read(data.join("saves/world/session.lock"))?,
        b"native world lock"
    );
    Ok(())
}

fn launch_input_fixture_plan(root: &Path) -> eyre::Result<BuildPlan> {
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = root.to_owned();
    plan.cache_dir = root.join("build/sfm-toolchain/native-project/launch-input-fixture");
    plan.state_dir = plan.cache_dir.join("state");
    fs::create_dir_all(&plan.state_dir)?;
    Ok(plan)
}

#[test]
fn runtime_launch_input_rewrite_preserves_distinct_same_prefix_paths() -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let plan = launch_input_fixture_plan(&root)?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    let session = root.join("session");
    fs::create_dir(&session)?;
    let jar = plan.cache_dir.join("foo.jar");
    let sibling = plan.cache_dir.join("foo.jar.extra");
    fs::write(&jar, b"jar")?;
    fs::write(&sibling, b"distinct sibling")?;
    let mut captured = BTreeMap::new();
    let mut budget = (0, 0);
    super::capture_mutable_launch_input(
        &context,
        &session,
        &jar,
        &mut captured,
        false,
        &mut budget,
    )?;
    let mut args = vec![format!("-Dfirst={};{}", jar.display(), sibling.display())];
    super::rewrite_owned_launch_values(
        &context,
        &session,
        &mut args,
        &mut BTreeMap::new(),
        &mut captured,
        &mut budget,
    )?;
    assert_eq!(captured.len(), 2);
    assert_eq!(
        fs::read(captured.get(&sibling).unwrap())?,
        b"distinct sibling"
    );
    assert!(!args[0].contains("foo.jar.extra.extra"));
    assert!(!args[0].contains(&plan.cache_dir.display().to_string()));
    let mappings = plan.cache_dir.join("mappings");
    let mappings_next = plan.cache_dir.join("mappings-next");
    for directory in [&mappings, &mappings_next] {
        fs::create_dir(directory)?;
        fs::write(
            directory.join("fields.csv"),
            directory.file_name().unwrap().to_string_lossy().as_bytes(),
        )?;
    }
    super::capture_mutable_launch_input(
        &context,
        &session,
        &mappings,
        &mut captured,
        false,
        &mut budget,
    )?;
    let mut args = vec![format!("-Dmapping={}", mappings_next.display())];
    super::rewrite_owned_launch_values(
        &context,
        &session,
        &mut args,
        &mut BTreeMap::new(),
        &mut captured,
        &mut budget,
    )?;
    assert_eq!(
        fs::read(captured.get(&mappings_next).unwrap().join("fields.csv"))?,
        b"mappings-next"
    );
    #[cfg(windows)]
    {
        let mut args = vec![
            format!("-Dalternate={}", jar.display())
                .replace('\\', "/")
                .to_ascii_uppercase(),
        ];
        super::rewrite_owned_launch_values(
            &context,
            &session,
            &mut args,
            &mut BTreeMap::new(),
            &mut captured,
            &mut budget,
        )?;
        assert_eq!(
            args[0],
            format!("-DALTERNATE={}", captured.get(&jar).unwrap().display())
        );
    };
    Ok(())
}

#[test]
fn runtime_launch_input_bounds_and_unresolved_paths_fail_closed() -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let plan = launch_input_fixture_plan(&root)?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    let session = root.join("session");
    fs::create_dir(&session)?;
    let large = plan.cache_dir.join("too-large.jar");
    fs::File::create(&large)?.set_len(1024 * 1024 * 1024 + 1)?;
    let mut captured = BTreeMap::new();
    assert!(
        super::capture_mutable_launch_input(
            &context,
            &session,
            &large,
            &mut captured,
            false,
            &mut (0, 0)
        )
        .is_err()
    );
    assert!(captured.is_empty());
    let unpinned = root.join("unbound.jar");
    fs::write(&unpinned, b"not a pinned shared artifact")?;
    assert!(
        super::capture_mutable_launch_input(
            &context,
            &session,
            &unpinned,
            &mut captured,
            false,
            &mut (0, 0)
        )
        .is_err()
    );
    let mut args = vec![format!(
        "-Dmissing={}",
        plan.cache_dir.join("missing.jar").display()
    )];
    assert!(
        super::rewrite_owned_launch_values(
            &context,
            &session,
            &mut args,
            &mut BTreeMap::new(),
            &mut captured,
            &mut (0, 0)
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn runtime_owned_log_consumers_ignore_a_later_sessions_console() -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let first = root.join("build/sfm-runtime/slots/1/launches/session-first/run/console.log");
    let second = root.join("build/sfm-runtime/slots/2/launches/session-second/run/console.log");
    for path in [&first, &second] {
        fs::create_dir_all(path.parent().unwrap())?;
    }
    fs::write(&first, b"first attempt: Test failed: sfm:original_target")?;
    fs::write(
        &second,
        b"later unrelated session: All 999 required tests passed :)",
    )?;
    let latest = root.join("build/sfm-toolchain/run/game-test/latest-session.json");
    fs::create_dir_all(latest.parent().unwrap())?;
    fs::write(
        &latest,
        format!("later session now points to {}", second.display()),
    )?;
    let (text, saved) = super::read_owned_game_test_bisect_log(&first, 1, "baseline")?;
    assert_eq!(text.as_bytes(), fs::read(&first)?);
    assert_eq!(fs::read(&saved)?, fs::read(&first)?);
    assert!(saved.starts_with(first.parent().unwrap()));
    super::publish_owned_preview_console(&first, &root)?;
    assert_eq!(
        fs::read(super::super::projection_preview_artifact_root(&root).join("console.log"))?,
        fs::read(&first)?
    );
    assert_ne!(fs::read(&first)?, fs::read(&second)?);
    assert!(fs::read_to_string(latest)?.contains(&second.display().to_string()));
    Ok(())
}

#[cfg(windows)]
#[test]
fn runtime_launch_long_dependency_and_directory_capture_preserves_exact_bytes() -> eyre::Result<()>
{
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let plan = launch_input_fixture_plan(&root)?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    let session = root.join("session");
    fs::create_dir(&session)?;
    let dependency = plan
        .cache_dir
        .join("dependencies")
        .join(format!("{}.jar", "d".repeat(180)));
    fs::create_dir_all(dependency.parent().unwrap())?;
    fs::write(&dependency, b"long owned dependency")?;
    let directory = plan.cache_dir.join("run/native-inputs");
    let relative = PathBuf::from("a".repeat(96))
        .join("b".repeat(96))
        .join("example.dll");
    fs::create_dir_all(directory.join(&relative).parent().unwrap())?;
    fs::write(directory.join(&relative), b"long nested native input")?;
    let mut captured = BTreeMap::new();
    let mut budget = (0, 0);
    for source in [&dependency, &directory] {
        let target = super::capture_mutable_launch_input(
            &context,
            &session,
            source,
            &mut captured,
            false,
            &mut budget,
        )?;
        assert_eq!(
            fs::read(if source == &directory {
                target.join(&relative)
            } else {
                target
            })?,
            if source == &directory {
                b"long nested native input".as_slice()
            } else {
                b"long owned dependency".as_slice()
            }
        );
    }
    let canonical = dunce::canonicalize(&dependency)?;
    assert_ne!(canonical, dependency);
    let target = captured.get(&canonical).unwrap();
    for spelling in [dependency.clone(), canonical.clone()] {
        let value = format!("-Dlibrary=\"{}\"", spelling.display());
        assert_eq!(
            super::rewrite_captured_launch_value(&value, &captured),
            format!("-Dlibrary=\"{}\"", target.display())
        );
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn runtime_launch_long_cache_parser_and_rewriter_admit_both_prefix_forms() -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let mut plan = launch_input_fixture_plan(&root)?;
    plan.cache_dir = root
        .join("long-cache")
        .join("a".repeat(112))
        .join("b".repeat(112));
    plan.state_dir = plan.cache_dir.join("state");
    fs::create_dir_all(&plan.state_dir)?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    let source = plan.cache_dir.join("library.jar");
    fs::write(&source, b"long cache library")?;
    let cache = dunce::canonicalize(&plan.cache_dir)?;
    let canonical = dunce::canonicalize(&source)?;
    assert_ne!(cache, plan.cache_dir);
    let session = root.join("session");
    fs::create_dir(&session)?;
    let mut captured = BTreeMap::new();
    let mut budget = (0, 0);
    let target = super::capture_mutable_launch_input(
        &context,
        &session,
        &source,
        &mut captured,
        false,
        &mut budget,
    )?;
    for spelling in [&source, &canonical] {
        let value = format!("-Dpath={}", spelling.display());
        let admitted = super::cache_path_in_launch_value(&value, &cache)?.unwrap();
        assert_eq!(dunce::canonicalize(admitted)?, canonical);
        let mut args = vec![value];
        super::rewrite_owned_launch_values(
            &context,
            &session,
            &mut args,
            &mut BTreeMap::new(),
            &mut captured,
            &mut budget,
        )?;
        assert_eq!(args[0], format!("-Dpath={}", target.display()));
    }
    let mut sibling = plan.cache_dir.clone().into_os_string();
    sibling.push("-sibling/library.jar");
    assert!(
        super::cache_path_in_launch_value(
            &format!("-Dpath={}", PathBuf::from(sibling).display()),
            &cache
        )?
        .is_none()
    );
    Ok(())
}

#[cfg(windows)]
#[test]
fn runtime_launch_rewrite_consumes_complete_prefix_and_keeps_unc_authority() -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let source = root
        .join("source")
        .join("a".repeat(112))
        .join("b".repeat(112))
        .join("input.jar");
    let target = root
        .join("target")
        .join("c".repeat(112))
        .join("d".repeat(112))
        .join("captured.jar");
    for path in [&source, &target] {
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, b"fixture")?;
    }
    let canonical_source = dunce::canonicalize(&source)?;
    let canonical_target = dunce::canonicalize(&target)?;
    for spelling in [&source, &canonical_source] {
        for destination in [&target, &canonical_target] {
            assert_eq!(
                super::replace_launch_path(
                    &format!("-Dpath={}", spelling.display()),
                    &canonical_source,
                    destination
                ),
                format!("-Dpath={}", destination.display())
            );
        }
    }
    let unc = Path::new(r"\\server\share\Owned\file.jar");
    assert!(super::launch_authority_matches(
        unc,
        r"\\?\UNC\server\share\Owned\file.jar"
    ));
    assert!(!super::launch_authority_matches(
        unc,
        r"\\?\UNC\SERVER\share\Owned\file.jar"
    ));
    assert!(!super::launch_authority_matches(
        unc,
        r"\\other\share\Owned\file.jar"
    ));
    Ok(())
}

#[cfg(windows)]
#[test]
fn runtime_launch_forbidden_gradle_roots_reject_long_descendants() -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let plan = launch_input_fixture_plan(&root)?;
    let forbidden = root
        .join("build/classes")
        .join("a".repeat(112))
        .join("b".repeat(112))
        .join("input.jar");
    fs::create_dir_all(forbidden.parent().unwrap())?;
    fs::write(&forbidden, b"synthetic forbidden Gradle output")?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    assert!(
        context
            .assert_allowed_input(&forbidden)
            .unwrap_err()
            .to_string()
            .contains("forbidden Gradle output")
    );
    let sibling = root.join("build/classes-sibling/input.jar");
    fs::create_dir_all(sibling.parent().unwrap())?;
    fs::write(&sibling, b"allowed synthetic sibling")?;
    context.assert_allowed_input(&sibling)?;
    Ok(())
}

#[cfg(windows)]
#[test]
fn runtime_launch_cache_parser_rejects_unc_aliases_and_unrewritable_embeddings() -> eyre::Result<()>
{
    let cache = Path::new(r"\\server\share\cache");
    for value in [
        r"-Dpath=\\SERVER\share\cache\input.jar",
        r"-Dpath=\\?\UNC\server\SHARE\cache\input.jar",
    ] {
        assert!(
            super::cache_path_in_launch_value(value, cache)
                .unwrap_err()
                .to_string()
                .contains("authority spelling")
        );
    }
    assert!(
        super::cache_path_in_launch_value(r"-Dpath=\\other\share\cache\input.jar", cache)?
            .is_none()
    );
    assert!(
        super::cache_path_in_launch_value(
            r"-Dpath=file:/C:/Owned/cache/input.jar",
            Path::new(r"C:\Owned\cache")
        )
        .unwrap_err()
        .to_string()
        .contains("token boundary")
    );
    Ok(())
}

#[cfg(windows)]
#[test]
fn runtime_launch_exempts_held_shared_roots_in_mod_classes_and_classpath() -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let plan = launch_input_fixture_plan(&root)?;
    let shared_classes = plan
        .cache_dir
        .join("build-snapshots/snapshot-1/project/classes");
    let shared_resources = plan
        .cache_dir
        .join("build-snapshots/snapshot-1/project/staged-resources");
    let mutable_jar = plan.cache_dir.join("project/extra.jar");
    fs::create_dir_all(&shared_classes)?;
    fs::create_dir_all(&shared_resources)?;
    fs::create_dir_all(mutable_jar.parent().unwrap())?;
    fs::write(&mutable_jar, b"mutable jar")?;
    let shared_classes = dunce::canonicalize(&shared_classes)?;
    let shared_resources = dunce::canonicalize(&shared_resources)?;
    let exempt = vec![shared_resources.clone(), shared_classes.clone()];
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    let session = root.join("session");
    fs::create_dir(&session)?;
    let mut captured = BTreeMap::new();
    let mut budget = (0, 0);
    let mod_classes = format!(
        "sfm%%{};sfm%%{}",
        shared_resources.display(),
        shared_classes.display()
    );
    let mut env = BTreeMap::from([("MOD_CLASSES".to_owned(), mod_classes.clone())]);
    let mut args = vec![format!(
        "{};{}",
        shared_classes.display(),
        mutable_jar.display()
    )];
    super::rewrite_owned_launch_values_with_shared_roots(
        &context,
        &session,
        &mut args,
        &mut env,
        &mut captured,
        &mut budget,
        &exempt,
    )?;
    assert_eq!(env["MOD_CLASSES"], mod_classes);
    assert!(args[0].starts_with(&format!("{};", shared_classes.display())));
    assert!(!args[0].contains(&mutable_jar.display().to_string()));
    assert_eq!(captured.len(), 1);
    Ok(())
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
    {
        let context = ExecutionContext::new(&plan, CancellationToken::new())?;
        assert!(!super::package_cache_matches(
            &context,
            &marker,
            "old-default-inputs"
        )?);
        super::write_package_cache_state(&context, &marker, "new-alternate-inputs")?;
        assert_eq!(fs::read(&marker)?, b"old-default-inputs");
    }
    plan.output_name = None;
    plan.rust_output_jar = default_output.clone();
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    assert!(super::package_cache_matches(
        &context,
        &marker,
        "old-default-inputs"
    )?);
    assert!(!super::package_cache_matches(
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
    assert!(super::project_package_writer_output(&plan, None).is_err());
    let mut admitted =
        super::fresh_jar_output::FreshJarOutput::prepare(&owner, &plan.rust_output_jar)?;
    assert!(super::project_package_writer_output(&plan, Some(&admitted)).is_err());
    let private = admitted.private_output_directory(&cache_root)?;
    assert_eq!(
        super::project_package_writer_output(&plan, Some(&admitted))?,
        private.path().join("reobfuscated.jar")
    );
    plan.cache_dir = cache_root.clone();
    let writer = admitted.private_output_path()?.to_path_buf();
    super::require_named_package_writer_absent(&plan, &writer, Some(&admitted))?;
    fs::write(&writer, b"unexpected existing private output")?;
    assert!(super::require_named_package_writer_absent(&plan, &writer, Some(&admitted)).is_err());
    plan.rust_output_jar = owner.join("build/libs/changed.jar");
    assert!(super::project_package_writer_output(&plan, Some(&admitted)).is_err());
    // Release held private ancestry before the TempDir cleanup.
    drop(admitted);
    drop(private);
    Ok(())
}

#[test]
fn fresh_jar_output_worktree_selection_is_refused_before_planning() {
    let mut options = test_build_options(Parallelism::Sequential);
    options.output_name = Some("fresh.jar".to_owned());
    let error = super::invoke_build(&options, &CancellationToken::new()).unwrap_err();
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
    let derived = super::native_cache_root::NativeCacheRoot::acquire(
        &external,
        &repository,
        &project,
        &java,
        &cancellation,
    )?;
    let marker = external.join(".sfm-native-cache-root.json");
    let before = fs::read(&marker)?;
    let planning = super::NativePlanningOptions {
        host: Default::default(),
        java_trust: Default::default(),
        cache_home: None,
        output_name: Some("fresh.jar".to_owned()),
        reuse_named_candidate: false,
        derived_cache_root: Some(derived),
        pinned_sdk: None,
        isolated_project_cache: None,
        mode: BuildMode::Plan,
        java_home: None,
        refresh: false,
        allow_local_artifact_cache: false,
        artifact_sources: Vec::new(),
        require_portable_artifacts: false,
    };
    let identity = BuildProjectIdentity::Worktree {
        branch: BranchName::from("1.19.2"),
        root: repository.clone(),
    };
    let error = super::create_plan_for_project(&planning, &identity, &cancellation).unwrap_err();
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

#[cfg(windows)]
#[test]
fn forge_build_hold_release_invalidates_path_only_library_cache() -> eyre::Result<()> {
    let plan = minimal_plan_for_paths();
    let context = catalog_release_packaging_resource_context(&plan);
    *context.minecraft_libraries_cache.lock().unwrap() =
        Some(vec![std::path::PathBuf::from("synthetic-old-library.jar")]);
    let mut holds = super::ForgeBuildHolds::default();
    holds.release_prelaunch_input_owners(&context)?;
    assert!(context.minecraft_libraries_cache.lock().unwrap().is_none());
    Ok(())
}

#[cfg(windows)]
#[test]
fn held_forge_sdk_image_reuses_hold_and_rechecks_membership() -> eyre::Result<()> {
    let owner = tempfile::tempdir()?;
    let home = owner.path().join("synthetic-sdk");
    for directory in ["bin", "lib", "conf"] {
        fs::create_dir_all(home.join(directory))?;
    }
    fs::write(home.join("bin/java.exe"), b"synthetic java")?;
    fs::write(home.join("lib/modules"), b"synthetic modules")?;
    let mut plan = minimal_plan_for_paths();
    plan.java.home = Some(home.clone());
    plan.java.execution_identity = Some("synthetic-sdk-identity".to_owned());
    let context = catalog_release_packaging_resource_context(&plan);
    let first = context.held_forge_sdk_image()?;
    let second = context.held_forge_sdk_image()?;
    assert!(
        Arc::ptr_eq(&first, &second),
        "one context must retain one SDK image"
    );
    fs::write(home.join("conf/new-selected-input.cfg"), b"new input")?;
    let error = context.held_forge_sdk_image().unwrap_err();
    assert!(
        format!("{error:#}").contains("SDK image gained a selected entry"),
        "{error:#}"
    );
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn linux_core_sdk_edit_prevents_project_output_recording() -> eyre::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;

    for core in ["bin/java", "bin/javac", "lib/modules", "release"] {
        for attack in ["contents", "replacement", "mode"] {
            let temp = tempfile::tempdir()?;
            let home = temp.path().join("sdk");
            for directory in ["bin", "conf", "lib"] {
                fs::create_dir_all(home.join(directory))?;
            }
            for name in ["bin/java", "bin/javac", "lib/modules", "release"] {
                fs::write(home.join(name), b"original SDK bytes")?;
                fs::set_permissions(home.join(name), fs::Permissions::from_mode(0o600))?;
            }
            let image = super::super::local_dependency_image::LocalDependencyImage::capture_home(
                &home,
                "synthetic-core-identity",
                &CancellationToken::new(),
            )?;
            let mut plan = minimal_plan_for_paths();
            plan.cache_dir = temp.path().join("project-cache");
            let classes = plan.cache_dir.join("project/classes");
            fs::create_dir_all(&classes)?;
            fs::write(classes.join("Example.class"), b"synthetic compiler output")?;
            let state = plan.cache_dir.join("project/main.inputs.sha1");
            let mut context = super::all_hit_compile_tests::context(&plan);
            context.compiler_image_identity = Some(image.identity().to_owned());
            context.compiler_image = Some(&image);
            super::write_project_java_cache(
                &context,
                &state,
                "before-edit",
                &[("classes", &classes)],
            )?;
            let retained = (
                fs::read(&state)?,
                fs::read(state.with_extension("outputs.json"))?,
            );
            let path = home.join(core);
            match attack {
                "contents" => fs::write(&path, b"modified SDK bytes")?,
                "replacement" => {
                    fs::rename(&path, temp.path().join("retained-original"))?;
                    fs::write(&path, b"original SDK bytes")?;
                    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
                }
                _ => fs::set_permissions(&path, fs::Permissions::from_mode(0o400))?,
            }
            assert!(
                super::write_project_java_cache(
                    &context,
                    &state,
                    "after-edit",
                    &[("classes", &classes)]
                )
                .is_err(),
                "{core}: {attack}"
            );
            let new_state = state.with_file_name("new.inputs.sha1");
            assert!(
                super::write_project_java_cache(
                    &context,
                    &new_state,
                    "after-edit",
                    &[("classes", &classes)]
                )
                .is_err(),
                "{core}: {attack}"
            );
            assert!(!new_state.exists());
            assert!(!new_state.with_extension("outputs.json").exists());
            assert_eq!(fs::read(&state)?, retained.0);
            assert_eq!(fs::read(state.with_extension("outputs.json"))?, retained.1);
        }
    }
    Ok(())
}

// Exercises actual local javac and the production Linux image/fingerprint/output
// admission functions. This is not an NFRT or pinned-Minecraft qualification.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires SFM_LINUX_CACHE_TEST_JAVA_HOME selecting an already installed local SDK; never acquires one"]
fn linux_existing_javac_warm_output_admission() -> eyre::Result<()> {
    let home = PathBuf::from(
        std::env::var_os("SFM_LINUX_CACHE_TEST_JAVA_HOME")
            .ok_or_else(|| eyre::eyre!("local SDK not supplied"))?,
    );
    let temporary = tempfile::tempdir()?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("project");
    plan.cache_dir = plan.minecraft_dir.join("build/sfm-toolchain");
    let source = plan.minecraft_dir.join("SFM.java");
    let classes = plan.cache_dir.join("project/classes");
    let resources = plan.cache_dir.join("project/resources");
    let refmap = resources.join("sfm.refmap.json");
    let state = plan.cache_dir.join("project/main.inputs.sha1");
    fs::create_dir_all(&classes)?;
    fs::create_dir_all(&resources)?;
    fs::write(
        &source,
        b"package ca.teamdman.sfm; public class SFM { public static final int VALUE = 1; }",
    )?;
    fs::write(&refmap, b"{}")?;
    let mut core = Vec::new();
    for name in ["bin/java", "bin/javac", "release", "lib/modules"] {
        core.extend_from_slice(
            super::ContentHash::from_path(&home.join(name), super::ContentHashAlgorithm::Blake3)?
                .to_string()
                .as_bytes(),
        );
    }
    let cancel = CancellationToken::new();
    let image = super::super::local_dependency_image::LocalDependencyImage::capture_home(
        &home,
        &crate::source_projection::provenance::sha256(&core),
        &cancel,
    )?;
    let mut context = ExecutionContext::new(&plan, cancel)?;
    context.verify_compilation_outputs = true;
    context.compiler_image_identity = Some(image.identity().to_owned());
    context.compiler_image = Some(&image);
    let mut child = std::process::Command::new(home.join("bin/javac"))
        .arg("-proc:none")
        .arg("-d")
        .arg(&classes)
        .arg(&source)
        .spawn()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        if let Some(status) = child.try_wait()? {
            eyre::ensure!(status.success(), "local javac failed");
            break;
        }
        if std::time::Instant::now() > deadline {
            child.kill()?;
            child.wait()?;
            eyre::bail!("bounded local javac test timed out");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let fingerprint =
        super::input_fingerprint(&context, "javac-main", std::slice::from_ref(&source), &[])?;
    super::write_project_java_cache(
        &context,
        &state,
        &fingerprint,
        &[("classes", &classes), ("resources", &resources)],
    )?;
    let output = super::required_main_class_output(&classes);
    let before = (fs::metadata(&output)?.modified()?, fs::read(&output)?);
    assert!(super::main_compilation_cache_matches(
        &context,
        &state,
        &fingerprint,
        &classes,
        &refmap
    )?);
    assert_eq!(fs::metadata(&output)?.modified()?, before.0);
    assert_eq!(fs::read(&output)?, before.1);
    fs::write(
        &source,
        b"package ca.teamdman.sfm; public class SFM { public static final int VALUE = 2; }",
    )?;
    let changed =
        super::input_fingerprint(&context, "javac-main", std::slice::from_ref(&source), &[])?;
    assert_ne!(fingerprint, changed);
    assert!(!super::main_compilation_cache_matches(
        &context, &state, &changed, &classes, &refmap
    )?);
    Ok(())
}

#[test]
fn missing_cache_requirement_survives_target_reports() -> eyre::Result<()> {
    for parallelism in [Parallelism::Sequential, Parallelism::Parallel { limit: 2 }] {
        let options = test_build_options(parallelism);
        let Err(error) = super::execute_targets(
            &options,
            vec![test_worktree_target("1.19.2", "fixture")],
            "cache-selection-fixture",
            &CancellationToken::new(),
            |_, _, _| Err(super::CacheHomeRequired.into()),
        ) else {
            eyre::bail!("cache selection failure must propagate");
        };
        assert!(error.downcast_ref::<super::CacheHomeRequired>().is_some());
    }
    Ok(())
}

#[test]
fn puppet_preview_fingerprint_uses_selected_release_ownership_without_flat_sources()
-> eyre::Result<()> {
    let (fixture, mut plan) = catalog_release_packaging_fixture_plan("1.19.2", "release")?;
    plan.lockfile_path = plan.minecraft_dir.join("sfm-toolchain.lock.json");
    let legacy_root = fixture.repository().join("platform/minecraft/src");
    assert!(!legacy_root.exists());
    let initial = game_puppet_preview_source_identity(&plan)?.source_fingerprint;

    fs::create_dir_all(&legacy_root)?;
    fs::write(
        legacy_root.join("Unselected.java"),
        b"class Unselected {}\n",
    )?;
    assert_eq!(
        game_puppet_preview_source_identity(&plan)?.source_fingerprint,
        initial,
        "a catalog launch must not fingerprint the unrelated legacy source tree"
    );
    let selected = fixture
        .repository()
        .join(CORE_ROOT)
        .join("src/main/java/Shared.java");
    let mut bytes = fs::read(&selected)?;
    bytes.extend_from_slice(b"// selected input changed\n");
    fs::write(selected, bytes)?;
    assert!(game_puppet_preview_source_identity(&plan).is_err());
    Ok(())
}

#[test]
fn puppet_preview_fingerprint_tracks_development_rendering_and_rejects_stale_owner()
-> eyre::Result<()> {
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
    let mut plan = minimal_plan_for_paths();
    fixture.publish(&key);
    plan.identity = prepare_catalog_identity(
        fixture.collect(&key)?.check_current()?,
        NATIVE_DEPENDENCY_PROFILE,
    )?;
    plan.minecraft_dir = plan.identity.minecraft_dir();
    plan.lockfile_path = plan.minecraft_dir.join("sfm-toolchain.lock.json");
    assert!(!fixture.repository().join("platform/minecraft/src").exists());
    let initial = game_puppet_preview_source_identity(&plan)?.source_fingerprint;

    let selected = fixture
        .repository()
        .join(CORE_ROOT)
        .join("src/main/java/Shared.java");
    let mut bytes = fs::read(&selected)?;
    bytes.extend_from_slice(b"// changed rendered development source\n");
    fs::write(selected, bytes)?;
    assert!(game_puppet_preview_source_identity(&plan).is_err());
    fixture.publish(&key);
    plan.identity = prepare_catalog_identity(
        fixture.collect(&key)?.check_current()?,
        NATIVE_DEPENDENCY_PROFILE,
    )?;
    assert_ne!(
        game_puppet_preview_source_identity(&plan)?.source_fingerprint,
        initial,
        "the same projection with changed selected rendering needs a new fingerprint"
    );
    Ok(())
}
