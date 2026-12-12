use crate::branch_targets::BranchName;
use crate::branch_targets::BranchQuery;
use crate::branch_targets::MinecraftVersion;
use crate::branch_targets::WorktreePath;
use crate::branch_targets::WorktreeTarget;
use crate::cancellation::CancellationToken;
use crate::jar_build;
use crate::jar_build::BuildExecutionOptions;
use crate::jar_build::ErrorAction;
use crate::jar_build::InvocationContext;
use crate::jar_build::JavaTrustConfig;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::Parallelism;
use crate::jar_build::ProjectBuildOptions;
use crate::jar_build::ProjectBuildRequest;
use crate::jar_build::ProjectTargets;
use crate::jar_build::TargetBatchOptions;
use crate::jar_build::engine::ArtifactId;
use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::ArtifactPortabilityAudit;
use crate::jar_build::engine::ArtifactProvenance;
use crate::jar_build::engine::ArtifactPurpose;
use crate::jar_build::engine::ArtifactSource;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::BuildProjectIdentity;
use crate::jar_build::engine::ExecutionContext;
use crate::jar_build::engine::JavaPlan;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::LoaderToolchainPlan;
use crate::jar_build::engine::MinecraftPlan;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::linux_forge_cache::State;
use crate::jar_build::engine::prepare_catalog_identity;
use crate::paths::AppHome;
use crate::paths::CacheHome;
use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
use crate::source_projection::core_inputs::CORE_ROOT;
use crate::source_projection::core_release_project_role_fixtures::projected_test_lock;
use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::collections::BTreeMap;
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;
use std::sync::atomic::AtomicBool;
use std::thread;

pub(super) fn legacy_sha1_hash(input: &str) -> ContentHash {
    ContentHash::parse_hex(input, ContentHashAlgorithm::Sha1).expect("test SHA-1 should parse")
}

pub(super) fn minimal_artifact() -> ArtifactPlan {
    ArtifactPlan {
        id: ArtifactId::from("artifact"),
        coordinate: Some("g:a:1".to_string()),
        repository: Some("Forge".to_string()),
        url: Some("https://example.test/a.jar".to_string()),
        cache_path: PathBuf::from("a.jar"),
        content_hash: Some(ContentHash::from_bytes(
            b"abc123",
            ContentHashAlgorithm::Blake3,
        )),
        downloaded: true,
        required_for: ArtifactPurpose::from("test"),
        provenance: minimal_provenance(),
    }
}

pub(super) fn minimal_provenance() -> ArtifactProvenance {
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

pub(in crate::jar_build::engine) fn minimal_plan_for_paths() -> BuildPlan {
    let artifact = minimal_artifact();
    BuildPlan {
        host: MinecraftToolchainEnvironment::default(),
        java_trust: JavaTrustConfig::default(),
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
        sdk_rechecked_once: Arc::new(AtomicBool::new(false)),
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

pub(super) fn test_invocation() -> InvocationContext {
    InvocationContext {
        host: MinecraftToolchainEnvironment::default(),
        java_trust: JavaTrustConfig::default(),
        app_home: AppHome(PathBuf::from("test-app-home")),
        cache_home: Some(CacheHome(PathBuf::from("test-cache"))),
    }
}

pub(super) fn test_build_request(parallelism: Parallelism) -> ProjectBuildRequest {
    ProjectBuildRequest {
        targets: ProjectTargets {
            selection: jar_build::BuildSelection::Worktree(BranchQuery::default()),
            skip_source_checks: false,
            plan_json: None,
            batch: TargetBatchOptions {
                error_action: ErrorAction::Bail,
                parallelism,
            },
        },
        build: ProjectBuildOptions {
            execution: BuildExecutionOptions {
                dry_run: true,
                ..Default::default()
            },
            ..Default::default()
        },
    }
}

pub(super) fn test_worktree_target(branch: &str, path: &str) -> WorktreeTarget {
    WorktreeTarget {
        branch: BranchName::from(branch),
        worktree_path: WorktreePath::from(PathBuf::from(path)),
        core: true,
        mc_version: Some(MinecraftVersion::parse(branch).expect("test branch should be version")),
    }
}

pub(super) fn serve_http_bodies(bodies: Vec<Vec<u8>>) -> (String, thread::JoinHandle<()>) {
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

pub(super) fn test_cancellation_token() -> CancellationToken {
    CancellationToken::new()
}

pub(super) fn run_git<const N: usize>(repo: &Path, args: [&str; N]) {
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

pub(super) fn git_stdout_test<const N: usize>(repo: &Path, args: [&str; N]) -> String {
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

pub(super) struct TestDir {
    pub(super) path: PathBuf,
    _dir: tempfile::TempDir,
}

impl TestDir {
    pub(super) fn new(name: &str) -> Self {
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

pub(super) fn catalog_release_packaging_properties(target: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("minecraft_version".to_owned(), target.to_owned()),
        ("mod_version".to_owned(), "4.34.0".to_owned()),
        ("mod_id".to_owned(), "sfm".to_owned()),
        ("mod_authors".to_owned(), "TeamDman".to_owned()),
    ])
}

pub(super) fn catalog_release_packaging_fixture_plan(
    target: &str,
    environment: &str,
) -> eyre::Result<(Fixture, BuildPlan)> {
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
        projected_test_lock(target, 4),
        false,
    )?;
    // Ordinary source resources belong to core/src discovery, never project_files.
    let owned_grammar = fixture
        .repository()
        .join(CORE_ROOT)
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

pub(super) fn catalog_release_packaging_resource_context(plan: &BuildPlan) -> ExecutionContext<'_> {
    // Isolated resource-helper test only: no SDK discovery or external launch.
    // The production packaging policy still validates the genuine frozen
    // project handle, exact recipe/tool and current authored/generated inputs.
    // This context is not used by execute_build or any process/Resolver API.
    ExecutionContext {
        plan,
        forbidden_input_roots: Vec::new(),
        allowed_input_dirs: RwLock::new(HashSet::new()),
        cancellation_token: CancellationToken::new(),
        minecraft_libraries_cache: Mutex::new(None),
        #[cfg(windows)]
        held_forge_dev_jar_path: Mutex::new(None),
        #[cfg(windows)]
        held_shared_preparation: Mutex::new(Vec::new()),
        #[cfg(any(windows, target_os = "linux"))]
        forge_sdk_image: Mutex::new(None),
        #[cfg(target_os = "linux")]
        linux_forge: Mutex::new(State::default()),
        selected_dependency_remaps: Mutex::new(None),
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
