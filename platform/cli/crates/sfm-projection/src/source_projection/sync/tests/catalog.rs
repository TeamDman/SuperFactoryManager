use super::super::catalog_projection_identity::CatalogProjectionIdentity;
use super::super::sync_catalog_projection::sync_catalog_projection;
use super::super::sync_mode::SyncMode;
use super::super::sync_projection::MANIFEST_FILE;
use super::fixture::catalog_artifact;
use super::fixture::catalog_files;
use super::fixture::catalog_identity;
use super::fixture::git_fixture;
use crate::source_projection::inputs::GENERATED_BANNER;
use crate::source_projection::projection_definitions::ProjectionDefinitions;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use crate::source_projection::sfm_projection_feature_registry::SfmProjectionFeatureRegistry;
use std::fs;

#[test]
fn named_sync_is_repeatable_without_history_and_hydration_needs_no_reconcile() {
    let temporary = tempfile::tempdir().unwrap();
    git_fixture(temporary.path());
    let destination = temporary.path().join("named");
    let identity = catalog_identity();
    let wanted = catalog_files("first\n");
    let dry = sync_catalog_projection(&destination, &identity, &wanted, SyncMode::DryRun).unwrap();
    assert_eq!(dry.created, ["src/main/java/Example.java"]);
    assert!(!destination.exists());
    sync_catalog_projection(&destination, &identity, &wanted, SyncMode::Apply).unwrap();
    assert!(!destination.join(MANIFEST_FILE).exists());
    assert!(
        !sync_catalog_projection(&destination, &identity, &wanted, SyncMode::Apply)
            .unwrap()
            .needs_write()
    );
    let output = destination.join("src/main/java/Example.java");
    fs::write(&output, "contributor\n").unwrap();
    drop(sync_catalog_projection(&destination, &identity, &wanted, SyncMode::Apply).unwrap_err());
    assert_eq!(fs::read(&output).unwrap(), b"contributor\n");
    let hydrated = catalog_files("contributor\n");
    assert!(
        !sync_catalog_projection(&destination, &identity, &hydrated, SyncMode::Apply)
            .unwrap()
            .needs_write()
    );
    sync_catalog_projection(&destination, &identity, &hydrated, SyncMode::Check).unwrap();
    assert!(!destination.join(MANIFEST_FILE).exists());
}

#[test]
fn named_sync_leaves_unselected_outputs_and_rejects_retired_reconcile() {
    let temporary = tempfile::tempdir().unwrap();
    git_fixture(temporary.path());
    let destination = temporary.path().join("named");
    let identity = catalog_identity();
    let wanted = catalog_files("first\n");
    sync_catalog_projection(&destination, &identity, &wanted, SyncMode::Apply).unwrap();
    let extra = destination.join("src/main/java/Extra.java");
    fs::write(&extra, "keep\n").unwrap();
    sync_catalog_projection(&destination, &identity, &wanted, SyncMode::Apply).unwrap();
    assert_eq!(fs::read(extra).unwrap(), b"keep\n");
    assert!(
        sync_catalog_projection(&destination, &identity, &wanted, SyncMode::Reconcile)
            .unwrap_err()
            .to_string()
            .contains("retired")
    );
}

#[test]
fn named_sync_reports_obsolete_generated_java_without_touching_unowned_files() {
    let temporary = tempfile::tempdir().unwrap();
    git_fixture(temporary.path());
    let destination = temporary.path().join("named");
    let identity = catalog_identity();
    let mut first = catalog_files("first\n");
    let obsolete = "src/main/java/Obsolete.java";
    let generated = format!("{GENERATED_BANNER}\nclass Obsolete {{}}\n");
    first.insert(obsolete.to_owned(), catalog_artifact(&generated));
    sync_catalog_projection(&destination, &identity, &first, SyncMode::Apply).unwrap();
    let unowned = destination.join("src/main/java/Unowned.java");
    fs::write(&unowned, "class Unowned {}\n").unwrap();

    let next = catalog_files("first\n");
    for mode in [SyncMode::Check, SyncMode::Apply] {
        let error = sync_catalog_projection(&destination, &identity, &next, mode)
            .unwrap_err()
            .to_string();
        assert!(error.contains(obsolete), "{error}");
    }
    assert_eq!(
        fs::read(destination.join(obsolete)).unwrap(),
        generated.as_bytes()
    );
    assert_eq!(fs::read(&unowned).unwrap(), b"class Unowned {}\n");

    let edited = format!("{GENERATED_BANNER}\n// contributor edit\n");
    fs::write(destination.join(obsolete), &edited).unwrap();
    for mode in [SyncMode::Check, SyncMode::Apply] {
        let error = sync_catalog_projection(&destination, &identity, &next, mode)
            .unwrap_err()
            .to_string();
        assert!(error.contains(obsolete), "{error}");
    }
    assert_eq!(
        fs::read(destination.join(obsolete)).unwrap(),
        edited.as_bytes()
    );
    assert_eq!(fs::read(&unowned).unwrap(), b"class Unowned {}\n");
}

#[test]
fn named_current_outputs_preserve_mode_and_git_root_requirements() {
    let temporary = tempfile::tempdir().unwrap();
    assert!(
        !temporary
            .path()
            .ancestors()
            .any(|path| path.join(".git").exists())
    );
    let destination = temporary.path().join("named");
    let identity = catalog_identity();
    let wanted = catalog_files("current\n");
    let output = destination.join("src/main/java/Example.java");
    fs::create_dir_all(output.parent().unwrap()).unwrap();
    fs::write(&output, "current\n").unwrap();
    for mode in [SyncMode::Apply, SyncMode::DryRun] {
        assert!(
            sync_catalog_projection(&destination, &identity, &wanted, mode)
                .unwrap_err()
                .to_string()
                .contains("not inside a Git worktree")
        );
    }
    let report =
        sync_catalog_projection(&destination, &identity, &wanted, SyncMode::Check).unwrap();
    assert_eq!(report.unchanged, ["src/main/java/Example.java"]);
    assert!(!report.needs_write());
    assert!(
        sync_catalog_projection(&destination, &identity, &wanted, SyncMode::Reconcile)
            .unwrap_err()
            .to_string()
            .contains("retired")
    );
    assert_eq!(fs::read(output).unwrap(), b"current\n");
    assert!(!destination.join(MANIFEST_FILE).exists());
}

#[test]
fn named_invalid_identity_historical_provenance_and_case_components_fail_before_writes() {
    let temporary = tempfile::tempdir().unwrap();
    let destination = temporary.path().join("named");
    for fault in ["key", "minecraft", "history", "overlay", "case", "state"] {
        let mut identity = catalog_identity();
        let mut wanted = catalog_files("first\n");
        match fault {
            "key" => identity.projection_key = "../escape".to_owned(),
            "minecraft" => {
                identity.target_id = "1.21.0".to_owned();
                identity.minecraft_version = "1.21.0".to_owned();
            }
            "history" => {
                wanted.values_mut().next().unwrap().source_path =
                    "platform/minecraft/release-baselines/old/Example.java".to_owned();
            }
            "overlay" => {
                wanted.values_mut().next().unwrap().overlay = Some("release-tag".to_owned());
            }
            "case" => {
                wanted.insert(
                    "src/Main/java/Other.java".to_owned(),
                    catalog_artifact("other\n"),
                );
            }
            "state" => {
                wanted.insert(".git/config".to_owned(), catalog_artifact("bad\n"));
            }
            _ => unreachable!(),
        }
        assert!(
            sync_catalog_projection(&destination, &identity, &wanted, SyncMode::Apply).is_err(),
            "accepted {fault}"
        );
        assert!(!destination.exists());
    }
}

#[test]
fn named_target_identity_comes_from_values_not_key_spelling() {
    let catalog = ProjectionDefinitions::from_json(r#"{"release/mc-1.19.2":{"minecraft_version":"1.21","mod_version":"4.34.0","environment":"dev","features":[]}}"#, &SfmProjectionFeatureRegistry::test_registry([])).unwrap();
    let identity = CatalogProjectionIdentity::from_catalog(&catalog, "release/mc-1.19.2").unwrap();
    assert_eq!(identity.target_id, "1.21.0");
    assert_eq!(identity.minecraft_version, "1.21");
    assert_eq!(identity.environment, ProjectionEnvironment::Dev);
    assert_eq!(
        identity.context_identity,
        catalog.context_identity(&identity.projection_key).unwrap()
    );
}
