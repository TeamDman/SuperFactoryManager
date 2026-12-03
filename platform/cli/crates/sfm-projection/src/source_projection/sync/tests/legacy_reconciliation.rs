use super::super::sync_mode::SyncMode;
use super::super::sync_projection::sync_projection;
use super::fixture::artifact;
use super::fixture::files;
use super::fixture::identity;
use std::collections::BTreeMap;
use std::fs;

#[test]
fn reconciliation_accepts_only_backpropagated_identical_output() {
    let temporary = tempfile::tempdir().unwrap();
    let destination = temporary.path().join("generated");
    let released = identity("released-4.34.0");
    sync_projection(&destination, &released, &files("before\n"), SyncMode::Apply).unwrap();
    let output = destination.join("src/main/java/Example.java");
    fs::write(&output, b"contributor edit\n").unwrap();

    let error = sync_projection(
        &destination,
        &released,
        &files("different source edit\n"),
        SyncMode::Reconcile,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("backpropagate"), "{error}");
    assert_eq!(fs::read(&output).unwrap(), b"contributor edit\n");

    let backpropagated = files("contributor edit\n");
    let error = sync_projection(&destination, &released, &backpropagated, SyncMode::Apply)
        .unwrap_err()
        .to_string();
    assert!(error.contains("backpropagate"), "{error}");
    let reconciled = sync_projection(
        &destination,
        &released,
        &backpropagated,
        SyncMode::Reconcile,
    )
    .unwrap();
    assert!(reconciled.created.is_empty() && reconciled.updated.is_empty());
    assert!(reconciled.manifest_changed);
    assert_eq!(fs::read(&output).unwrap(), b"contributor edit\n");
    sync_projection(&destination, &released, &backpropagated, SyncMode::Check).unwrap();
}

#[test]
fn stale_outputs_and_unowned_collisions_are_not_deleted_or_adopted() {
    let temporary = tempfile::tempdir().unwrap();
    let destination = temporary.path().join("generated");
    let mut first = files("first\n");
    first.insert("src/main/java/Old.java".to_owned(), artifact("old\n"));
    sync_projection(
        &destination,
        &identity("released-4.34.0"),
        &first,
        SyncMode::Apply,
    )
    .unwrap();
    let stale_error = sync_projection(
        &destination,
        &identity("released-4.34.0"),
        &files("first\n"),
        SyncMode::Apply,
    )
    .unwrap_err()
    .to_string();
    assert!(
        stale_error.contains("stale generated files"),
        "{stale_error}"
    );
    assert!(destination.join("src/main/java/Old.java").exists());

    let collision = destination.join("src/main/java/Collision.java");
    fs::write(&collision, b"already here\n").unwrap();
    first.insert(
        "src/main/java/Collision.java".to_owned(),
        artifact("already here\n"),
    );
    let collision_error = sync_projection(
        &destination,
        &identity("released-4.34.0"),
        &first,
        SyncMode::Apply,
    )
    .unwrap_err()
    .to_string();
    assert!(
        collision_error.contains("unowned file"),
        "{collision_error}"
    );
    assert_eq!(fs::read(collision).unwrap(), b"already here\n");
}

#[test]
fn reconciliation_accepts_explicit_removal_of_a_stale_owned_file() {
    let temporary = tempfile::tempdir().unwrap();
    let destination = temporary.path().join("generated");
    let identity = identity("released-4.34.0");
    let mut original = files("first\n");
    original.insert("src/main/java/Old.java".to_owned(), artifact("old\n"));
    sync_projection(&destination, &identity, &original, SyncMode::Apply).unwrap();
    let stale = destination.join("src/main/java/Old.java");
    let wanted = files("first\n");

    let error = sync_projection(&destination, &identity, &wanted, SyncMode::Reconcile)
        .unwrap_err()
        .to_string();
    assert!(error.contains("stale generated files"), "{error}");
    assert_eq!(fs::read(&stale).unwrap(), b"old\n");

    fs::remove_file(&stale).unwrap();
    let error = sync_projection(&destination, &identity, &wanted, SyncMode::Apply)
        .unwrap_err()
        .to_string();
    assert!(error.contains("is missing"), "{error}");

    let report = sync_projection(&destination, &identity, &wanted, SyncMode::Reconcile).unwrap();
    assert!(report.manifest_changed);
    assert!(report.created.is_empty() && report.updated.is_empty());
    assert!(!stale.exists());
    sync_projection(&destination, &identity, &wanted, SyncMode::Check).unwrap();
}

#[test]
fn rejects_unknown_or_noncanonical_paths_before_creating_root() {
    let temporary = tempfile::tempdir().unwrap();
    let destination = temporary.path().join("generated");
    for invalid in [
        "../escape.java",
        "src//Example.java",
        "C:/Example.java",
        "src/CON.java",
        "src\\Example.java",
    ] {
        let bad = BTreeMap::from([(invalid.to_owned(), artifact("output"))]);
        assert!(
            sync_projection(
                &destination,
                &identity("released-4.34.0"),
                &bad,
                SyncMode::Apply
            )
            .is_err(),
            "{invalid} should be rejected"
        );
        assert!(!destination.exists());
    }
    let case_collision = BTreeMap::from([
        ("src/A.java".to_owned(), artifact("one")),
        ("src/a.java".to_owned(), artifact("two")),
    ]);
    let _ = sync_projection(
        &destination,
        &identity("released-4.34.0"),
        &case_collision,
        SyncMode::Apply,
    )
    .unwrap_err();
    let parent_collision = BTreeMap::from([
        ("src/Folder".to_owned(), artifact("one")),
        ("src/folder/A.java".to_owned(), artifact("two")),
    ]);
    let _ = sync_projection(
        &destination,
        &identity("released-4.34.0"),
        &parent_collision,
        SyncMode::Apply,
    )
    .unwrap_err();
    assert!(!destination.exists());
}

#[test]
fn presets_need_separate_roots_and_cannot_claim_each_others_outputs() {
    let temporary = tempfile::tempdir().unwrap();
    let released_root = temporary.path().join("released");
    let development_root = temporary.path().join("development");
    sync_projection(
        &released_root,
        &identity("released-4.34.0"),
        &files("released\n"),
        SyncMode::Apply,
    )
    .unwrap();
    sync_projection(
        &development_root,
        &identity("current"),
        &files("development\n"),
        SyncMode::Apply,
    )
    .unwrap();
    assert_eq!(
        fs::read(released_root.join("src/main/java/Example.java")).unwrap(),
        b"released\n"
    );
    assert_eq!(
        fs::read(development_root.join("src/main/java/Example.java")).unwrap(),
        b"development\n"
    );
    let error = sync_projection(
        &released_root,
        &identity("current"),
        &files("development\n"),
        SyncMode::Apply,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("belongs to"), "{error}");
    assert_eq!(
        fs::read(released_root.join("src/main/java/Example.java")).unwrap(),
        b"released\n"
    );
    let mut redefined_release = identity("released-4.34.0");
    redefined_release.preset_definition_identity = format!("blake3:{}", "b".repeat(64));
    let error = sync_projection(
        &released_root,
        &redefined_release,
        &files("released\n"),
        SyncMode::Apply,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("belongs to"), "{error}");
}
