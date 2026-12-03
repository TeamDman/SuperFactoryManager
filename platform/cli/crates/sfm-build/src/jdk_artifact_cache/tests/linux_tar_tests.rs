use super::super::audit_pinned_jbrsdk::audit_pinned_jbrsdk_zip;
use super::super::verified_pinned_jbrsdk::acquire_pinned_jbrsdk_zip_with;
use super::super::verified_pinned_jbrsdk::acquire_verified_pinned_jbrsdk_zip_with;
use super::fixtures::fixture_paths;
use super::fixtures::pin_for;
use super::fixtures::sdk_tar;
use std::fs;
use std::io::Write as _;
use std::path::PathBuf;

#[cfg(target_os = "linux")]
#[test]
fn linux_tar_is_verified_installed_rechecked_and_audited() {
    use std::os::unix::fs::PermissionsExt as _;
    let bytes = sdk_tar();
    let mut pin = pin_for(&bytes);
    pin.artifacts[0].platform = "linux-x64".to_owned();
    pin.artifacts[0].url = pin.artifacts[0]
        .url
        .replace("windows-x64", "linux-x64")
        .replace(".zip", ".tar.gz");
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
    let home = image.home().to_path_buf();
    assert_eq!(
        fs::metadata(home.join("bin/java"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o755
    );
    assert_eq!(
        fs::read_link(home.join("legal/LICENSE")).unwrap(),
        PathBuf::from("../lib/LICENSE")
    );
    image
        .recheck_for(root.path(), &pin, &pin.artifacts[0])
        .unwrap();
    audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).unwrap();
    let alias_parent = tempfile::tempdir().unwrap();
    let alias = alias_parent.path().join("linked-cache");
    std::os::unix::fs::symlink(root.path(), &alias).unwrap();
    assert!(audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], &alias).is_err());
    drop(image);
    let mut image = acquire_verified_pinned_jbrsdk_zip_with(
        &pin,
        &pin.artifacts[0],
        root.path(),
        true,
        |_, _| panic!("offline tar reuse must not fetch"),
    )
    .unwrap();
    assert_eq!(image.home(), home);
    fs::write(home.join("bin/java"), b"tampered").unwrap();
    image
        .recheck_for(root.path(), &pin, &pin.artifacts[0])
        .unwrap();
    assert!(audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn linux_tar_wrong_download_hash_cannot_publish_an_install() {
    let bytes = sdk_tar();
    let mut pin = pin_for(&bytes);
    pin.artifacts[0].platform = "linux-x64".to_owned();
    pin.artifacts[0].url = pin.artifacts[0]
        .url
        .replace("windows-x64", "linux-x64")
        .replace(".zip", ".tar.gz");
    let root = tempfile::tempdir().unwrap();
    assert!(
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, file| {
            file.write_all(b"wrong")?;
            Ok(())
        })
        .is_err()
    );
    assert!(!fixture_paths(root.path(), &pin).home.exists());
}

#[cfg(target_os = "linux")]
#[test]
fn malformed_but_hash_matching_tar_cannot_publish_or_seal() {
    let bytes = b"not a valid gzip archive";
    let mut pin = pin_for(bytes);
    pin.artifacts[0].platform = "linux-x64".to_owned();
    pin.artifacts[0].url = pin.artifacts[0]
        .url
        .replace("windows-x64", "linux-x64")
        .replace(".zip", ".tar.gz");
    let root = tempfile::tempdir().unwrap();
    assert!(
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, file| {
            file.write_all(bytes)?;
            Ok(())
        })
        .is_err()
    );
    assert!(!fixture_paths(root.path(), &pin).home.exists());
    assert!(!fixture_paths(root.path(), &pin).seal.exists());
}
