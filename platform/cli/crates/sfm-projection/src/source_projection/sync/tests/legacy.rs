use super::super::sync_mode::SyncMode;
use super::super::sync_projection::MANIFEST_FILE;
use super::super::sync_projection::sync_projection;
use super::fixture::artifact;
use super::fixture::files;
use super::fixture::identity;
use std::fs;

#[test]
fn repeated_sync_is_byte_identical_and_check_is_read_only() {
    let temporary = tempfile::tempdir().unwrap();
    let destination = temporary.path().join("generated");
    let desired = files("class Example {}\n");
    let dry = sync_projection(
        &destination,
        &identity("released-4.34.0"),
        &desired,
        SyncMode::DryRun,
    )
    .unwrap();
    assert_eq!(dry.created, vec!["src/main/java/Example.java"]);
    assert!(!destination.exists());
    let _ = sync_projection(
        &destination,
        &identity("released-4.34.0"),
        &desired,
        SyncMode::Check,
    )
    .unwrap_err();
    let first = sync_projection(
        &destination,
        &identity("released-4.34.0"),
        &desired,
        SyncMode::Apply,
    )
    .unwrap();
    assert!(first.needs_write());
    let manifest_before = fs::read(destination.join(MANIFEST_FILE)).unwrap();
    let output_before = fs::read(destination.join("src/main/java/Example.java")).unwrap();
    let second = sync_projection(
        &destination,
        &identity("released-4.34.0"),
        &desired,
        SyncMode::Apply,
    )
    .unwrap();
    assert!(!second.needs_write());
    assert_eq!(
        manifest_before,
        fs::read(destination.join(MANIFEST_FILE)).unwrap()
    );
    assert_eq!(
        output_before,
        fs::read(destination.join("src/main/java/Example.java")).unwrap()
    );
    assert!(
        !sync_projection(
            &destination,
            &identity("released-4.34.0"),
            &desired,
            SyncMode::Check
        )
        .unwrap()
        .needs_write()
    );
}

#[test]
fn clean_updates_and_manifest_only_changes_are_supported() {
    let temporary = tempfile::tempdir().unwrap();
    let destination = temporary.path().join("generated");
    let released = identity("released-4.34.0");
    sync_projection(&destination, &released, &files("first\n"), SyncMode::Apply).unwrap();
    let next = files("second\n");
    let preview = sync_projection(&destination, &released, &next, SyncMode::DryRun).unwrap();
    assert_eq!(preview.updated, vec!["src/main/java/Example.java"]);
    let _ = sync_projection(&destination, &released, &next, SyncMode::Check).unwrap_err();
    let result = sync_projection(&destination, &released, &next, SyncMode::Apply).unwrap();
    assert_eq!(result.updated, preview.updated);
    assert_eq!(
        fs::read(destination.join("src/main/java/Example.java")).unwrap(),
        b"second\n"
    );

    let manifest_before = fs::read(destination.join(MANIFEST_FILE)).unwrap();
    let mut source_only = next;
    source_only
        .get_mut("src/main/java/Example.java")
        .unwrap()
        .source_bytes
        .extend_from_slice(b" // changed source");
    let result = sync_projection(&destination, &released, &source_only, SyncMode::Apply).unwrap();
    assert!(result.created.is_empty() && result.updated.is_empty());
    assert!(result.manifest_changed);
    assert_ne!(
        manifest_before,
        fs::read(destination.join(MANIFEST_FILE)).unwrap()
    );
    assert_eq!(
        fs::read(destination.join("src/main/java/Example.java")).unwrap(),
        b"second\n"
    );
}

#[test]
fn edited_output_blocks_every_write_and_preserves_unrelated_files() {
    let temporary = tempfile::tempdir().unwrap();
    let destination = temporary.path().join("generated");
    let first = files("class Example {}\n");
    sync_projection(
        &destination,
        &identity("released-4.34.0"),
        &first,
        SyncMode::Apply,
    )
    .unwrap();
    let unrelated = destination.join("README.md");
    fs::write(&unrelated, b"contributor note\n").unwrap();
    let output = destination.join("src/main/java/Example.java");
    fs::write(&output, b"contributor edit\n").unwrap();
    let manifest_before = fs::read(destination.join(MANIFEST_FILE)).unwrap();
    let mut next = files("new generated content\n");
    next.insert("src/main/java/Other.java".to_owned(), artifact("other\n"));
    let error = sync_projection(
        &destination,
        &identity("released-4.34.0"),
        &next,
        SyncMode::Apply,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("was edited"), "{error}");
    assert_eq!(fs::read(&output).unwrap(), b"contributor edit\n");
    assert!(!destination.join("src/main/java/Other.java").exists());
    assert_eq!(
        fs::read(destination.join(MANIFEST_FILE)).unwrap(),
        manifest_before
    );
    assert_eq!(fs::read(unrelated).unwrap(), b"contributor note\n");
}
