use super::super::sync_mode::SyncMode;
#[cfg(windows)]
use super::super::sync_projection::MANIFEST_FILE;
use super::super::sync_projection::sync_projection;
#[cfg(unix)]
use super::fixture::artifact;
#[cfg(windows)]
use super::fixture::create_junction;
#[cfg(windows)]
use super::fixture::files;
use super::fixture::identity;
#[cfg(unix)]
use std::collections::BTreeMap;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;

#[cfg(windows)]
#[test]
fn rejects_junction_in_generated_file_parent_without_writing_outside() {
    let temporary = tempfile::tempdir().unwrap();
    let destination = temporary.path().join("generated");
    let outside = temporary.path().join("outside");
    fs::create_dir(&destination).unwrap();
    fs::create_dir(&outside).unwrap();
    let sentinel = outside.join("sentinel.txt");
    fs::write(&sentinel, b"outside is unchanged\n").unwrap();
    let junction = destination.join("src");
    create_junction(&junction, &outside);

    let result = sync_projection(
        &destination,
        &identity("released-4.34.0"),
        &files("class Example {}\n"),
        SyncMode::Apply,
    );
    // Remove this exact junction before TempDir cleans up either tree.
    fs::remove_dir(&junction).unwrap();
    let error = result.unwrap_err().to_string();
    assert!(error.contains("reparse point"), "{error}");
    assert_eq!(fs::read(sentinel).unwrap(), b"outside is unchanged\n");
    assert!(!outside.join("main").exists());
    assert!(!destination.join(MANIFEST_FILE).exists());
}

#[cfg(windows)]
#[test]
fn rejects_junction_as_destination_root_without_writing_outside() {
    let temporary = tempfile::tempdir().unwrap();
    let outside = temporary.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let sentinel = outside.join("sentinel.txt");
    fs::write(&sentinel, b"outside is unchanged\n").unwrap();
    let destination = temporary.path().join("generated");
    create_junction(&destination, &outside);

    let result = sync_projection(
        &destination,
        &identity("released-4.34.0"),
        &files("class Example {}\n"),
        SyncMode::Apply,
    );
    // Remove this exact junction before TempDir cleans up either tree.
    fs::remove_dir(&destination).unwrap();
    let error = result.unwrap_err().to_string();
    assert!(error.contains("reparse point"), "{error}");
    assert_eq!(fs::read(sentinel).unwrap(), b"outside is unchanged\n");
    assert!(!outside.join("src").exists());
    assert!(!outside.join(MANIFEST_FILE).exists());
}

#[cfg(unix)]
#[test]
fn generated_gradle_wrapper_is_executable() {
    let temporary = tempfile::tempdir().unwrap();
    let destination = temporary.path().join("generated");
    let files = BTreeMap::from([("gradlew".to_owned(), artifact("#!/bin/sh\n"))]);
    sync_projection(
        &destination,
        &identity("released-4.34.0"),
        &files,
        SyncMode::Apply,
    )
    .unwrap();
    let mode = fs::metadata(destination.join("gradlew"))
        .unwrap()
        .permissions()
        .mode();
    assert_ne!(mode & 0o111, 0);
}
