use super::fixtures::TestDir;
use super::fixtures::git_stdout_test;
use super::fixtures::minimal_plan_for_paths;
use super::fixtures::run_git;
use super::fixtures::test_cancellation_token;
use crate::cancellation::CancellationToken;
use crate::git_fixture;
use crate::jar_build::JavaTrustConfig;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::engine;
use crate::jar_build::engine::ArtifactId;
use crate::jar_build::engine::ArtifactLockEntry;
use crate::jar_build::engine::ArtifactLockfile;
use crate::jar_build::engine::ArtifactProvenance;
use crate::jar_build::engine::ArtifactPurpose;
use crate::jar_build::engine::ArtifactSource;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::Repository;
use crate::jar_build::engine::Resolver;
use crate::jar_build::engine::SourceBuildProvenance;
use crate::jar_build::engine::SourceBuildSystem;
use crate::jar_build::engine::build_artifact_lockfile;
use crate::jar_build::engine::cargo_source_build_target_dir;
use crate::jar_build::engine::source_build_provenance;
use crate::jar_build::engine::source_git_provenance;
#[cfg(windows)]
use crate::jar_build::source_build_external_inputs::staged_for_runner_test;
#[cfg(windows)]
use crate::jar_build::source_build_receipt::EXTERNAL_INPUTS_KEY;
use crate::jar_build::source_build_receipt::RECEIPT_KEY;
use crate::source_cache::SourceCacheLayout;
use crate::toolchain_lockfile_schema;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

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
    git_fixture::commit(&source_root, "initial mekanism artifacts");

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
    git_fixture::commit(&source_root, "initial Vox artifact");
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
    git_fixture::commit(&source_root, "fake source build");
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
        schema_version: toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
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
            source_git: Some(engine::SourceGitProvenance {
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
    let source_git = engine::SourceGitProvenance {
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
        schema_version: toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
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
    engine::write_artifact_provenance(&cache_path, &stale)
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
        engine::read_artifact_provenance(&cache_path)
            .expect("repaired sidecar should parse")
            .expect("repaired sidecar should exist")
            .source_relative_path
            .as_deref(),
        Some(output_path.as_path())
    );
    assert_source_build_provenance_requires_pom(
        &resolver,
        &coordinate,
        test_dir.path.join("maven-cache"),
        lockfile,
    );
}

fn assert_source_build_provenance_requires_pom(
    resolver: &Resolver,
    coordinate: &MavenCoordinate,
    maven_cache: PathBuf,
    mut malformed: ArtifactLockfile,
) {
    assert!(
        resolver
            .resolve_pom_runtime_dependencies(coordinate)
            .is_err(),
        "source-build provenance alone must not authorize an empty runtime closure"
    );
    malformed.artifacts[0].source_build = None;
    let malformed_resolver = Resolver::new(
        maven_cache,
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
            .resolve_pom_runtime_dependencies(coordinate)
            .is_err(),
        "missing source-build provenance must not bypass POM admission"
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
    git_fixture::commit(&repo, "initial artifact");

    let clean = source_git_provenance(&artifact).expect("clean provenance should be available");
    assert_eq!(
        fs::canonicalize(&clean.root).expect("git root should canonicalize"),
        fs::canonicalize(&repo).expect("repo should canonicalize")
    );
    assert_eq!(clean.commit.len(), 40);
    assert_ne!(clean.branch, "");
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
fn producer_pinned_gradle_direct_invocation_refuses_before_checkout() {
    let fixture = tempfile::tempdir().unwrap();
    let checkout = fixture.path().join("checkout");
    let repository = fixture.path().join("repository");
    let mut environment = BTreeMap::new();
    environment.insert(RECEIPT_KEY.to_owned(), "a".repeat(64));
    let build = SourceBuildProvenance {
        build_system: SourceBuildSystem::GradleWrapper,
        tasks: vec!["jar".to_owned()],
        environment,
        output_path: PathBuf::from("build/libs/output.jar"),
    };
    let error = engine::materialize_gradle_wrapper_source_build(
        &JavaTrustConfig::default(),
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
    let staged = staged_for_runner_test()?;
    let project = staged.project_root().to_path_buf();
    let gradle_home = staged.gradle_home().to_path_buf();
    let fixture = tempfile::tempdir()?;
    let gradle = fixture.path().join("fake-gradle.bat");
    let java_home = fixture.path().join("jdk");
    fs::create_dir(&java_home)?;
    fs::write(
        &gradle,
        b"@echo off\r\necho %* > invocation-args.txt\r\necho %GRADLE_USER_HOME% > invocation-home.txt\r\necho %JAVA_HOME% > invocation-java.txt\r\necho %BUILD_NUMBER% > invocation-build.txt\r\nif defined SFM_PRODUCER_RECEIPT_SHA256 > invocation-receipt.txt echo set\r\nmkdir build\\libs 2>NUL\r\n> build\\libs\\output.jar echo synthetic output\r\n",
    )?;
    let mut environment = BTreeMap::new();
    environment.insert(RECEIPT_KEY.to_owned(), "a".repeat(64));
    environment.insert(EXTERNAL_INPUTS_KEY.to_owned(), "b".repeat(64));
    environment.insert("BUILD_NUMBER".to_owned(), "86".to_owned());
    let build = SourceBuildProvenance {
        build_system: SourceBuildSystem::GradleWrapper,
        tasks: vec!["jar".to_owned(), "apiJar".to_owned()],
        environment,
        output_path: PathBuf::from("build/libs/output.jar"),
    };
    let tools = engine::VerifiedProducerToolchain {
        gradle_executable: gradle,
        java_home: java_home.clone(),
    };
    let staged = engine::run_verified_gradle_source_build(
        &JavaTrustConfig::default(),
        &CancellationToken::new(),
        &build,
        staged,
        &tools,
    )?;
    let args = fs::read_to_string(project.join("invocation-args.txt"))?;
    assert!(args.contains("--no-daemon"));
    assert!(args.contains("--offline --dependency-verification strict"));
    assert!(args.contains("jar apiJar"));
    assert_eq!(
        fs::read_to_string(project.join("invocation-home.txt"))?.trim(),
        gradle_home.to_string_lossy()
    );
    assert_eq!(
        fs::read_to_string(project.join("invocation-java.txt"))?.trim(),
        java_home.to_string_lossy()
    );
    assert_eq!(
        fs::read_to_string(project.join("invocation-build.txt"))?.trim(),
        "86"
    );
    assert!(!project.join("invocation-receipt.txt").exists());
    assert!(project.join("gradle/verification-metadata.xml").is_file());
    let artifact = fs::read(project.join("build/libs/output.jar"))?;
    assert!(artifact.starts_with(b"synthetic output"));
    drop(staged);
    assert!(!project.exists());
    assert!(!gradle_home.exists());
    Ok(())
}

#[cfg(windows)]
#[test]
fn verified_gradle_runner_refuses_unlisted_environment_before_spawn() -> eyre::Result<()> {
    let staged = staged_for_runner_test()?;
    let project = staged.project_root().to_path_buf();
    let fixture = tempfile::tempdir()?;
    let gradle = fixture.path().join("fake-gradle.bat");
    let java_home = fixture.path().join("jdk");
    fs::create_dir(&java_home)?;
    fs::write(&gradle, b"@echo off\r\necho ran > unexpectedly-ran.txt\r\n")?;
    let mut environment = BTreeMap::new();
    environment.insert(RECEIPT_KEY.to_owned(), "a".repeat(64));
    environment.insert(EXTERNAL_INPUTS_KEY.to_owned(), "b".repeat(64));
    environment.insert("GRADLE_USER_HOME".to_owned(), "untrusted".to_owned());
    let build = SourceBuildProvenance {
        build_system: SourceBuildSystem::GradleWrapper,
        tasks: vec!["jar".to_owned()],
        environment,
        output_path: PathBuf::from("build/libs/output.jar"),
    };
    let tools = engine::VerifiedProducerToolchain {
        gradle_executable: gradle,
        java_home,
    };
    let result = engine::run_verified_gradle_source_build(
        &JavaTrustConfig::default(),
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
