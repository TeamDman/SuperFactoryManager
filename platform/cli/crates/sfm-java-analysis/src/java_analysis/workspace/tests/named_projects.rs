use super::super::super::JavaClasspathMode;
use super::super::java_source_workspace::JavaSourceWorkspace;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::mod_version::ModVersion;
use crate::source_projection::core_catalog::fixture_catalog_json;
use crate::source_projection::projection_definition::ProjectionDefinition;
use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use crate::source_projection::projection_definitions::ProjectionDefinitions;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use crate::source_projection::sfm_projection_feature_registry::SfmProjectionFeatureRegistry;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

#[test]
fn all_twenty_named_generated_workspaces_keep_distinct_catalog_identities() -> eyre::Result<()> {
    let temporary = tempfile::tempdir()?;
    let mut identities = BTreeSet::new();
    for (target, minecraft_version) in SUPPORTED_TARGETS {
        let java_release = match target {
            "26.1.2" => "25",
            "1.21.0" | "1.21.1" => "21",
            _ => "17",
        };
        for environment in [ProjectionEnvironment::Release, ProjectionEnvironment::Dev] {
            let key = format!("explicit/{}/mc-{target}", environment.as_str());
            let root = temporary
                .path()
                .join("platform/minecraft/projections")
                .join(&key);
            write_workspace_catalog(
                temporary.path(),
                &key,
                minecraft_version,
                environment,
                false,
            )?;
            write_named_workspace_fixture(&root, minecraft_version, java_release)?;
            let workspace = JavaSourceWorkspace::resolve_generated_project_with_cache(
                &MinecraftToolchainEnvironment::default(),
                &root,
                &temporary.path().join("empty-jdk-cache"),
                &temporary.path().join("isolated-source-cache"),
                None,
            )?;
            assert_eq!(workspace.context.branch, format!("project:{key}"));
            assert_eq!(workspace.context.minecraft_version, minecraft_version);
            assert_eq!(workspace.context.java_release, java_release);
            assert_eq!(
                workspace.context.classpath_mode,
                JavaClasspathMode::Isolated
            );
            assert_eq!(workspace.classpath_entries.len(), 0);
            assert_eq!(workspace.files.len(), 1);
            assert!(identities.insert(workspace.context.index_fingerprint));
        }
    }
    assert_eq!(identities.len(), 20);
    Ok(())
}

#[test]
fn named_workspace_context_revision_and_environment_invalidate_index_identity() -> eyre::Result<()>
{
    let temporary = tempfile::tempdir()?;
    let key = "arbitrary/nested/context";
    let root = temporary
        .path()
        .join("platform/minecraft/projections")
        .join(key);
    let mut identities = BTreeSet::new();
    for (environment, feature) in [
        (ProjectionEnvironment::Release, false),
        (ProjectionEnvironment::Dev, false),
        (ProjectionEnvironment::Dev, true),
    ] {
        write_workspace_catalog(temporary.path(), key, "1.19.2", environment, feature)?;
        write_named_workspace_fixture(&root, "1.19.2", "17")?;
        let workspace = JavaSourceWorkspace::resolve_generated_project_with_cache(
            &MinecraftToolchainEnvironment::default(),
            &root,
            &temporary.path().join("empty-jdk-cache"),
            &temporary.path().join("isolated-source-cache"),
            None,
        )?;
        assert_eq!(workspace.context.branch, "project:arbitrary/nested/context");
        assert!(identities.insert(workspace.context.index_fingerprint));
    }
    assert_eq!(identities.len(), 3);
    Ok(())
}

pub(super) fn write_named_workspace_fixture(
    root: &Path,
    minecraft_version: &str,
    java_release: &str,
) -> eyre::Result<()> {
    let source = root.join("src/main/java/example");
    let java = root.join("gradle/java-toolchain").join(minecraft_version);
    fs::create_dir_all(&source)?;
    fs::create_dir_all(&java)?;
    fs::write(
        root.join("settings.gradle"),
        "rootProject.name = 'fixture'\n",
    )?;
    fs::write(
        java.join("java-toolchain.gradle"),
        format!("JavaLanguageVersion.of({java_release})\n"),
    )?;
    fs::write(
        source.join("Example.java"),
        "package example; public class Example {}\n",
    )?;
    Ok(())
}

pub(super) fn write_workspace_catalog(
    repo: &Path,
    key: &str,
    minecraft_version: &str,
    environment: ProjectionEnvironment,
    feature: bool,
) -> eyre::Result<()> {
    let path = repo.join(CATALOG_PATH);
    fs::create_dir_all(path.parent().unwrap())?;
    let catalog = ProjectionDefinitions(BTreeMap::from([(
        key.to_owned(),
        ProjectionDefinition {
            mod_version: ModVersion::parse("4.34.0").unwrap(),
            minecraft_version: minecraft_version.to_owned(),
            oracle: None,
            environment,
            features: if feature {
                vec!["example".to_owned()]
            } else {
                vec![]
            },
        },
    )]));
    fs::write(
        path,
        fixture_catalog_json(
            &catalog.to_json(&SfmProjectionFeatureRegistry::test_registry(["example"]))?,
            r#"{"example":{"supported_targets":["1.19.2"],"requires":[]}}"#,
        ),
    )?;
    Ok(())
}
