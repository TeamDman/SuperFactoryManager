use super::super::audit_pinned_jbrsdk::audit_pinned_jbrsdk_zip;
use super::super::verified_pinned_jbrsdk::acquire_verified_pinned_jbrsdk_zip_with;
use super::fixtures::fixture_paths;
use super::fixtures::pin_for;
use super::fixtures::sdk_zip;
use std::fs;
use std::io::Write as _;

#[cfg(windows)]
#[test]
fn long_cache_root_publishes_archive_install_and_seal() {
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("x".repeat(201));
    fs::create_dir(&root).unwrap();
    let archive = fixture_paths(&root, &pin).archive;
    assert!(archive.to_string_lossy().len() > 260);
    let image = acquire_verified_pinned_jbrsdk_zip_with(
        &pin,
        &pin.artifacts[0],
        &root,
        false,
        |_, file| {
            file.write_all(&bytes)?;
            Ok(())
        },
    )
    .unwrap();
    assert!(archive.is_file());
    assert!(image.home().join("bin/java.exe").is_file());
    assert!(fixture_paths(&root, &pin).seal.is_file());
    drop(image);
    let reused =
        acquire_verified_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], &root, true, |_, _| {
            unreachable!("sealed hit must not fetch")
        })
        .unwrap();
    drop(reused);
}

#[cfg(windows)]
#[test]
fn held_verified_archive_blocks_writes_and_replacement_until_drop() {
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let root = tempfile::tempdir().unwrap();
    let archive = fixture_paths(root.path(), &pin).archive;
    let mut image = acquire_verified_pinned_jbrsdk_zip_with(
        &pin,
        &pin.artifacts[0],
        root.path(),
        false,
        |_, file| {
            file.write_all(&bytes)?;
            Ok(())
        },
    )
    .unwrap();
    assert!(fs::write(&archive, b"changed").is_err());
    assert!(fs::rename(&archive, root.path().join("replacement.zip")).is_err());
    image
        .recheck_for(root.path(), &pin, &pin.artifacts[0])
        .unwrap();
    drop(image);
    fs::write(&archive, b"changed").unwrap();
    // The sealed hit deliberately trusts tool-owned bytes between runs.
    let reused = acquire_verified_pinned_jbrsdk_zip_with(
        &pin,
        &pin.artifacts[0],
        root.path(),
        true,
        |_, _| unreachable!("sealed cache hit must not fetch"),
    )
    .unwrap();
    drop(reused);
    assert!(audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).is_err());
}

#[cfg(windows)]
#[test]
fn held_verified_install_blocks_selected_writes_and_audit_finds_new_member() {
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let root = tempfile::tempdir().unwrap();
    let mut image = acquire_verified_pinned_jbrsdk_zip_with(
        &pin,
        &pin.artifacts[0],
        root.path(),
        false,
        |_, file| {
            file.write_all(&bytes)?;
            Ok(())
        },
    )
    .unwrap();
    let extra = image.home().join("lib/extra.dll");
    let inserted = fs::write(&extra, b"unexpected member").is_ok();
    let recheck = image
        .recheck_for(root.path(), &pin, &pin.artifacts[0])
        .map(|_| ());
    drop(image);
    if inserted {
        assert!(
            recheck.is_err(),
            "held directory membership must detect a new child"
        );
        assert!(audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).is_err());
    } else {
        recheck.unwrap();
    }
}
