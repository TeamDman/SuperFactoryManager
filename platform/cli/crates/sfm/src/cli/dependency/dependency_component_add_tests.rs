use super::*;
use crate::cli::dependency::dependency_add_cli::ArtifactFetcher;
use sfm_build::dependency_inventory::DependencyInventory;
use sfm_core::branch_targets::BranchName;
use sfm_core::branch_targets::WorktreePath;
use sfm_core::branch_targets::WorktreeTarget;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use sfm_lockfile::toolchain_lockfile_schema::read_current;
use sfm_lockfile::toolchain_lockfile_schema::version::v4::ArtifactLockfileV4;
use std::fs;

struct FixtureFetcher {
    expected_url: String,
    bytes: Vec<u8>,
}

impl ArtifactFetcher for FixtureFetcher {
    fn fetch(
        &self,
        url: &str,
        _cancellation_token: &CancellationToken,
    ) -> eyre::Result<Option<Vec<u8>>> {
        Ok((url == self.expected_url).then(|| self.bytes.clone()))
    }
}

#[test]
fn adding_mekanism_api_preserves_main_component() {
    let directory = tempfile::tempdir().expect("temp directory");
    let cache_home = CacheHome(directory.path().join("isolated-cache"));
    let mut lockfile = read_current(include_str!(
        "../../../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json"
    ))
    .expect("v3 fixture");
    let mekanism = lockfile
        .dependencies
        .iter_mut()
        .find(|dependency| dependency.id == "mekanism")
        .expect("Mekanism fixture");
    let removed = mekanism
        .components
        .iter()
        .find(|component| component.id == "api")
        .map(|component| component.derived_checks.artifact_id.clone());
    mekanism
        .components
        .retain(|component| component.id != "api");
    if let Some(artifact_id) = removed {
        lockfile
            .artifacts
            .retain(|artifact| artifact.id != artifact_id);
    }
    let input = ArtifactLockfileV4::from_v3(lockfile.clone())
        .to_canonical_json()
        .expect("fixture JSON");
    let lockfile_path = directory.path().join("sfm-toolchain.lock.json");
    fs::write(&lockfile_path, &input).expect("fixture lockfile");
    let inventory = DependencyInventory {
        target: WorktreeTarget {
            branch: BranchName::from("1.19.2"),
            worktree_path: WorktreePath::from(directory.path().to_path_buf()),
            core: true,
            mc_version: None,
        },
        lockfile_path: lockfile_path.clone(),
        cache_home,
        original_input: input,
        lockfile,
    };
    let coordinate = "mekanism:Mekanism:1.19.2-10.3.9.13:api";
    let expected_url = concat!(
        "https://modmaven.dev/mekanism/Mekanism/1.19.2-10.3.9.13/",
        "Mekanism-1.19.2-10.3.9.13-api.jar"
    );
    let bytes = b"controlled Mekanism API artifact".to_vec();
    let args = DependencyAddArgs {
        id: "mekanism".to_owned(),
        projection: None,
        repo_root: None,
        branch: Some(BranchSelector::from("1.19.2".to_owned())),
        maven: Some(coordinate.to_owned()),
        curseforge_project: None,
        curseforge_file: None,
        kind: None,
        role: None,
        curseforge_api_key: None,
        curseforge_token: None,
        curseforge_op_secret: None,
        scope: vec![DependencyScopeV3::Compile],
        repository: Some("modmaven".to_owned()),
        artifact_treatment: Some(ArtifactTreatmentV3::Plain),
        bundle_accepted_version_range: None,
        bundle_artifact_version: None,
        bundle_is_obfuscated: false,
        display_name: None,
        project_url: None,
        notes: None,
    };

    let report = add_component(
        inventory,
        &args,
        "api",
        &CancellationToken::new(),
        &FixtureFetcher {
            expected_url: expected_url.to_owned(),
            bytes: bytes.clone(),
        },
    )
    .expect("component add");

    assert_eq!(report.component_id, "api");
    assert_eq!(
        report.hash,
        ContentHash::from_bytes(&bytes, ContentHashAlgorithm::Blake3)
    );
    assert_mekanism_api_component(&lockfile_path);
}

fn assert_mekanism_api_component(lockfile_path: &Path) {
    let written = read_current(&fs::read_to_string(lockfile_path).expect("updated lockfile read"))
        .expect("updated v3 lockfile");
    let mekanism = written
        .dependencies
        .iter()
        .find(|dependency| dependency.id == "mekanism")
        .expect("Mekanism remains");
    assert_eq!(mekanism.components.len(), 2);
    assert!(
        mekanism
            .components
            .iter()
            .any(|component| component.id == "main")
    );
    let api = mekanism
        .components
        .iter()
        .find(|component| component.id == "api")
        .expect("API component");
    assert_eq!(
        api.declaration.artifact_treatment,
        ArtifactTreatmentV3::Plain
    );
    assert_eq!(api.declaration.scopes, [DependencyScopeV3::Compile]);
}
