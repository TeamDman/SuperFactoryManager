use super::HeldInstalledEntry;
use std::fs;

#[cfg(windows)]
#[test]
fn held_directory_membership_rejects_new_child_with_unchanged_metadata_observation() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(directory.path().join("existing.dll"), b"existing").unwrap();
    let held = HeldInstalledEntry::open(directory.path(), false).unwrap();
    let before = held.handle.metadata().unwrap();
    held.recheck_with_metadata(|_| Ok(before.clone())).unwrap();

    fs::write(directory.path().join("new.dll"), b"new member").unwrap();
    // Reproduce Windows returning unchanged directory size/timestamps.
    // Object identity, safe path checks and member enumeration remain real.
    let error = held
        .recheck_with_metadata(|_| Ok(before.clone()))
        .unwrap_err();
    assert!(error.to_string().contains("directory membership changed"));
    assert!(held.recheck().is_err());
}

#[cfg(windows)]
#[test]
fn held_directory_membership_rejects_same_names_with_changed_member_kind() {
    let directory = tempfile::tempdir().unwrap();
    let child = directory.path().join("member");
    fs::write(&child, b"file").unwrap();
    let held = HeldInstalledEntry::open(directory.path(), false).unwrap();
    let before = held.handle.metadata().unwrap();
    held.recheck_with_metadata(|_| Ok(before.clone())).unwrap();

    fs::remove_file(&child).unwrap();
    fs::create_dir(&child).unwrap();
    let error = held
        .recheck_with_metadata(|_| Ok(before.clone()))
        .unwrap_err();
    assert!(error.to_string().contains("directory membership changed"));
}
