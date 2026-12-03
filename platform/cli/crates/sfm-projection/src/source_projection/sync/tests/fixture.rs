use super::super::catalog_projection_identity::CatalogProjectionIdentity;
use super::super::output_paths::absolute_root;
use super::super::projected_artifact::ProjectedArtifact;
use super::super::projection_identity::ProjectionIdentity;
use crate::git_fixture;
use crate::source_projection::core_inputs::CORE_ROOT;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use std::collections::BTreeMap;
use std::fs;
#[cfg(windows)]
use std::os::windows::fs::MetadataExt as _;
use std::path::Path;
#[cfg(windows)]
use std::process::Command;

#[test]
fn sync_requires_an_explicit_absolute_destination() {
    let error = absolute_root(Path::new("relative-projection")).unwrap_err();
    assert!(error.to_string().contains("must be absolute"));
}

#[cfg(windows)]
pub(super) fn create_junction(link: &Path, target: &Path) {
    let output = Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "junction setup failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_ne!(
        fs::symlink_metadata(link).unwrap().file_attributes() & 0x0000_0400,
        0,
        "fixture must be a Windows reparse point"
    );
}

pub(super) fn identity(preset: &str) -> ProjectionIdentity {
    ProjectionIdentity {
        target_id: "mc_1_19_2".to_owned(),
        minecraft_version: "1.19.2".to_owned(),
        preset_id: preset.to_owned(),
        preset_definition_identity: format!("blake3:{}", "a".repeat(64)),
    }
}

pub(super) fn artifact(output: &str) -> ProjectedArtifact {
    ProjectedArtifact {
        related_references: None,
        source_path: "src/main/java/Example.java".to_owned(),
        source_bytes: b"class Example {}\n".to_vec(),
        output_bytes: output.as_bytes().to_vec(),
        overlay: None,
    }
}

pub(super) fn files(output: &str) -> BTreeMap<String, ProjectedArtifact> {
    BTreeMap::from([("src/main/java/Example.java".to_owned(), artifact(output))])
}

pub(super) fn catalog_identity() -> CatalogProjectionIdentity {
    CatalogProjectionIdentity {
        target_id: "1.19.2".to_owned(),
        minecraft_version: "1.19.2".to_owned(),
        projection_key: "custom/nested/key".to_owned(),
        environment: ProjectionEnvironment::Release,
        context_identity: format!("blake3:{}", "a".repeat(64)),
    }
}

pub(super) fn catalog_artifact(output: &str) -> ProjectedArtifact {
    let mut artifact = artifact(output);
    artifact.source_path = format!("{CORE_ROOT}/{}", artifact.source_path);
    artifact
}

pub(super) fn catalog_files(output: &str) -> BTreeMap<String, ProjectedArtifact> {
    BTreeMap::from([(
        "src/main/java/Example.java".to_owned(),
        catalog_artifact(output),
    )])
}

pub(super) fn git_fixture(root: &Path) {
    git_fixture::init(root);
}
