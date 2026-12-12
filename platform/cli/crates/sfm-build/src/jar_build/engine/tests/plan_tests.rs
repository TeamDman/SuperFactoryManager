use super::fixtures::minimal_artifact;
use super::fixtures::minimal_plan_for_paths;
use crate::branch_targets::BranchName;
use crate::branch_targets::MinecraftVersion;
use crate::jar_build::JavaTrustConfig;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::engine;
use crate::jar_build::engine::ArtifactLockfile;
use crate::jar_build::engine::ArtifactPortabilityAudit;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::BuildProjectIdentity;
use crate::jar_build::engine::DependencyPlan;
use crate::jar_build::engine::DependencySource;
use crate::jar_build::engine::ForgeUserdevConfig;
use crate::jar_build::engine::GraphNode;
use crate::jar_build::engine::JavaPlan;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::LoaderToolchainPlan;
use crate::jar_build::engine::McpConfigJson;
use crate::jar_build::engine::McpConfigPlan;
use crate::jar_build::engine::MinecraftPlan;
use crate::jar_build::engine::MinecraftVersionJson;
use crate::jar_build::engine::MojangVersionManifest;
use crate::jar_build::engine::NodeStatus;
use crate::jar_build::engine::RunKind;
use crate::jar_build::engine::minecraft_library_jars_from_version_json;
use crate::source_projection::provenance::sha256;
use crate::toolchain_lockfile_schema;
use crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
use crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "BuildPlan JSON fixture is intentionally explicit"
)]
fn facet_json_serializes_plan_without_embedded_lockfile() {
    let artifact = minimal_artifact();
    let plan = BuildPlan {
        host: MinecraftToolchainEnvironment::default(),
        java_trust: JavaTrustConfig::default(),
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
        sdk_rechecked_once: Arc::new(AtomicBool::new(false)),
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
            schema_version: toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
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
        forge_userdev: Some(engine::ForgeUserdevPlan {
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
            artifact_treatment: ArtifactTreatmentV3::Plain,
            data_run_policy: DataRunPolicyV3::Include,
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
fn named_compile_preserves_complete_legacy_build_plan_wire() {
    let encoded = facet_json::to_string_pretty(&minimal_plan_for_paths())
        .expect("existing complete plan must serialize");
    assert_eq!(encoded.len(), 4279);
    assert_eq!(
        sha256(encoded.as_bytes()),
        "sha256:14106f776a5ca86f609d735fea05e3d2c4236136957d711ad9cf93c95a0a1f33"
    );
}
