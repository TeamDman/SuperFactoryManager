use super::fixtures::TestDir;
use super::fixtures::legacy_sha1_hash;
use super::fixtures::minimal_plan_for_paths;
use super::fixtures::minimal_provenance;
use crate::branch_targets::BranchName;
use crate::branch_targets::BranchQuery;
use crate::branch_targets::WorktreePath;
use crate::branch_targets::WorktreeTarget;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildSelection;
use crate::jar_build::ErrorAction;
use crate::jar_build::Parallelism;
use crate::jar_build::engine;
use crate::jar_build::engine::ArtifactAuditIssueKind;
use crate::jar_build::engine::ArtifactAuditOptions;
use crate::jar_build::engine::ArtifactAuditSeverity;
use crate::jar_build::engine::ArtifactLockEntry;
use crate::jar_build::engine::ArtifactLockfile;
use crate::jar_build::engine::ArtifactProvenance;
use crate::jar_build::engine::ArtifactSource;
use crate::jar_build::engine::DependencyLockEntry;
use crate::jar_build::engine::DependencyPlan;
use crate::jar_build::engine::DependencySource;
use crate::jar_build::engine::Repository;
use crate::jar_build::engine::SourceBuildProvenance;
use crate::jar_build::engine::SourceBuildSystem;
use crate::jar_build::engine::artifact_portability_audit;
use crate::jar_build::engine::audit_artifact_lockfile;
use crate::jar_build::engine::audit_artifacts_for_target;
use crate::jar_build::engine::build_artifact_lockfile;
use crate::jar_build::engine::enforce_portable_artifacts;
use crate::jar_build::engine::portable_cache_path;
use crate::jar_build::engine::project_v3_artifact_lockfile;
use crate::jar_build::engine::read_optional_artifact_lockfile;
use crate::jar_build::engine::refresh_maintained_lockfile_document;
use crate::paths::AppHome;
use crate::paths::CacheHome;
use crate::toolchain_lockfile_schema;
use crate::toolchain_lockfile_schema::version::v3;
use crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
use crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3;
use crate::toolchain_lockfile_schema::version::v4;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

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
        schema_version: toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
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
        artifact_treatment: ArtifactTreatmentV3::Plain,
        data_run_policy: DataRunPolicyV3::Include,
        notation: "g:a:1".to_string(),
        resolved_notation: "g:a:1".to_string(),
        source: DependencySource::Maven,
        cache_path: artifact_path,
        url: Some("https://example.test/a-1.jar".to_string()),
        dynamic_version: false,
    }];
    plan.lockfile = Some(ArtifactLockfile {
        neoform: None,
        schema_version: toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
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
fn artifact_refresh_preserves_v4_features_and_profiles() {
    let input = include_str!("../../../../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json");
    let before = toolchain_lockfile_schema::parse_document(input)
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
    let after = toolchain_lockfile_schema::parse_document(&output)
        .expect("refreshed document should remain valid v4")
        .into_v4();
    assert_eq!(after.schema_version, 4);
    assert_eq!(after.features, before.features);
    assert_eq!(after.profiles, before.profiles);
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
    plan.artifacts[0].provenance.source_git = Some(engine::SourceGitProvenance {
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
        artifact_treatment: ArtifactTreatmentV3::Plain,
        data_run_policy: DataRunPolicyV3::Include,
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
        selection: BuildSelection::Worktree(BranchQuery::parse("main")?),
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
fn artifact_audit_resolves_and_audits_catalog_projection_targets() -> eyre::Result<()> {
    use crate::source_projection::ProjectionName;
    use crate::source_projection::core_catalog::write_project_catalog_fixture;
    use crate::source_projection::sfm_repo_path::SfmRepoPath;

    let fixture = TestDir::new("projection-artifact-audit");
    let checkout = fixture.path.join("checkout");
    let project_root = write_project_catalog_fixture(&checkout, "sfm-4.35.0/mc-1.19.2", "1.19.2")?;
    write_test_artifact_lockfile(
        &project_root.join("sfm-toolchain.lock.json"),
        &fixture.path.join("cache").join("minecraft-toolchain"),
        vec![],
        vec![],
    );
    let selection = BuildSelection::Projection {
        repo_root: SfmRepoPath::try_from(checkout.as_path())?,
        projections: vec![ProjectionName::parse("sfm-4.35.0/mc-1.19.2")?],
    };
    let options = ArtifactAuditOptions {
        app_home: AppHome(fixture.path.join("app")),
        cache_home: CacheHome(fixture.path.join("cache")),
        selection,
        report_json: None,
        require_portable_artifacts: false,
        error_action: ErrorAction::Bail,
        parallelism: Parallelism::Sequential,
    };
    let targets = options
        .selection
        .resolve_project_targets(&options.app_home)?;
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].branch.as_str(), "sfm-4.35.0/mc-1.19.2");
    let report = audit_artifacts_for_target(&options, &targets[0], &CancellationToken::new())?;
    assert!(report.report.passed);
    Ok(())
}

#[test]
fn artifact_audit_reader_accepts_checked_in_schema_v4_lockfile() {
    let lockfile_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/sample-v4-sfm-toolchain.lock.json");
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
        toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION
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

fn write_test_artifact_lockfile(
    path: &Path,
    common_cache: &Path,
    artifacts: Vec<ArtifactLockEntry>,
    _dependencies: Vec<DependencyLockEntry>,
) {
    let mc_path = common_cache.join("minecraft/versions/1.19.2/version.json");
    let loader_path = common_cache
        .join("maven/net/minecraftforge/forge/1.19.2-43.4.0/forge-1.19.2-43.4.0-userdev.jar");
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
    let lockfile = test_artifact_lockfile(lock_artifacts, mc_hash, loader_hash);
    fs::write(
        path,
        lockfile
            .to_canonical_json()
            .expect("schema-4 test lockfile should serialize"),
    )
    .expect("lockfile should be written");
}

fn test_artifact_lockfile(
    lock_artifacts: Vec<v3::ArtifactV3>,
    mc_hash: ContentHash,
    loader_hash: ContentHash,
) -> v4::ArtifactLockfileV4 {
    v4::ArtifactLockfileV4 {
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
    }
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
            engine::resolve_locked_artifact_path(Path::new(value), root, cache),
            cache.join("maven/g/a.jar")
        );
    }
    assert_eq!(
        engine::resolve_locked_artifact_path(Path::new("relative.jar"), root, cache),
        root.join("relative.jar")
    );
    let absolute = env::current_dir().unwrap().join("artifact.jar");
    assert_eq!(
        engine::resolve_locked_artifact_path(&absolute, root, cache),
        absolute
    );
}
