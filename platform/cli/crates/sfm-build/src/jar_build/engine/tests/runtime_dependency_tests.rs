use super::fixtures::legacy_sha1_hash;
use crate::cancellation::CancellationToken;
use crate::jar_build::ClientPuppetOptions;
use crate::jar_build::ClientRunOptions;
use crate::jar_build::GameTestServerOptions;
use crate::jar_build::RunAction;
use crate::jar_build::engine;
use crate::jar_build::engine::DependencyPlan;
use crate::jar_build::engine::DependencySource;
use crate::jar_build::engine::MinecraftVersionJson;
use crate::jar_build::engine::Resolver;
use crate::jar_build::engine::RunKind;
use crate::jar_build::engine::minecraft_library_jars_from_version_json;
use crate::jar_build::engine::run_dependency_configurations;
use crate::jar_build::engine::should_include_plain_run_dependencies;
use crate::jar_build::engine::should_include_project_run_dependencies;
use crate::jar_build::engine::should_keep_split_minecraft_runtime_entry;
use crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use zip::write::SimpleFileOptions;

#[test]
fn neogradle_routes_mod_descriptors_to_mod_discovery() -> eyre::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("dependency.jar");
    for (entry, is_mod) in [
        ("example/Library.class", false),
        ("META-INF/neoforge.mods.toml", true),
        ("META-INF/mods.toml", true),
    ] {
        let mut jar = zip::ZipWriter::new(fs::File::create(&path)?);
        jar.start_file(entry, SimpleFileOptions::default())?;
        jar.finish()?;
        assert_eq!(engine::neogradle_has_mod_descriptor(&path)?, is_mod);
    }
    Ok(())
}

#[test]
fn solo_client_dependency_exclusion_applies_to_client_smoke() {
    assert!(!should_include_project_run_dependencies(
        &RunAction::Client(ClientRunOptions {
            client_solo: true,
            ..Default::default()
        })
    ));
    assert!(!should_include_project_run_dependencies(
        &RunAction::ClientSmoke { solo: true }
    ));
    assert!(should_include_plain_run_dependencies(&RunAction::Client(
        ClientRunOptions {
            client_solo: true,
            ..Default::default()
        }
    )));
    assert!(should_include_plain_run_dependencies(
        &RunAction::ClientSmoke { solo: true }
    ));
    assert!(should_include_plain_run_dependencies(
        &RunAction::ClientPuppet(ClientPuppetOptions::default())
    ));
    assert!(should_include_project_run_dependencies(
        &RunAction::ClientPuppet(ClientPuppetOptions::default())
    ));
    assert!(should_include_project_run_dependencies(
        &RunAction::GameTestServer(GameTestServerOptions::default())
    ));
    assert!(should_include_project_run_dependencies(&RunAction::Client(
        ClientRunOptions::default()
    )));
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
    let classpath = engine::build_junit_runtime_classpath(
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

    assert!(!engine::dependency_selected_for_run(
        "implementation",
        DataRunPolicyV3::Exclude,
        RunKind::Data
    ));
    assert!(engine::dependency_selected_for_run(
        "implementation",
        DataRunPolicyV3::Include,
        RunKind::Data
    ));
    assert!(!engine::dependency_selected_for_run(
        "testImplementation",
        DataRunPolicyV3::Include,
        RunKind::Data
    ));
    assert!(engine::dependency_selected_for_run(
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
            data_run_policy: DataRunPolicyV3::Exclude,
            notation: "org.appliedenergistics:guideme:21.1.1".to_owned(),
            resolved_notation: "org.appliedenergistics:guideme:21.1.1".to_owned(),
            source: DependencySource::Maven,
            cache_path: fixture.path().join("guideme.jar"),
            url: None,
            dynamic_version: false,
        };
        let planned =
            engine::add_transitive_runtime_dependency_plans(&resolver, vec![root.clone()])?;
        assert_eq!(planned.len(), 1);
        assert_eq!(planned[0].resolved_notation, root.resolved_notation);
        assert_eq!(planned[0].cache_path, root.cache_path);
        assert_eq!(
            planned[0].artifact_treatment,
            ArtifactTreatmentV3::LoaderManagedMod
        );
        root.artifact_treatment = ArtifactTreatmentV3::Plain;
        let error = engine::add_transitive_runtime_dependency_plans(&resolver, vec![root])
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
