use super::super::JdkCachePaths;
use super::super::audit_pinned_jbrsdk::audit_pinned_jbrsdk_zip;
#[cfg(windows)]
use super::super::jdk_cache_paths::archive_name;
use super::super::verified_pinned_jbrsdk::acquire_pinned_jbrsdk_zip_with;
use super::super::verified_pinned_jbrsdk::acquire_verified_pinned_jbrsdk_zip_with;
#[cfg(windows)]
use super::super::verified_pinned_jbrsdk::open_existing_pinned_jbrsdk;
use super::fixtures::fixture_paths;
use super::fixtures::pin_for;
use super::fixtures::sdk_zip;
use crate::file_identity;
use std::fs;
use std::fs::File;
use std::io;
use std::io::Write as _;
use std::path::Path;

#[test]
fn sdk_slot_uses_selected_version_build_and_platform() {
    let root = Path::new("cache");
    let pin = pin_for(b"one");
    let expected = fixture_paths(root, &pin);
    let same_coordinates = pin_for(b"different pin");
    assert_eq!(fixture_paths(root, &same_coordinates).home, expected.home);
    assert_eq!(
        expected.home.file_name().unwrap(),
        "JetBrains-jbrsdk-17.0.14-windows-x64-b1367.22"
    );
    let mut changed = pin.clone();
    changed.build = "b1367.23".into();
    changed.artifacts[0].url = changed.artifacts[0].url.replace("1367.22", "1367.23");
    assert_ne!(fixture_paths(root, &changed).home, expected.home);
    changed.artifacts[0].platform = "windows-aarch64".into();
    changed.artifacts[0].url = changed.artifacts[0]
        .url
        .replace("windows-x64", "windows-aarch64");
    assert_ne!(fixture_paths(root, &changed).archive, expected.archive);
}

#[cfg(windows)]
#[test]
fn check_existing_sdk_leaves_an_archive_only_cache_as_is() -> eyre::Result<()> {
    let root = tempfile::tempdir()?;
    let cache = root.path().join("sdk");
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let artifact = &pin.artifacts[0];
    drop(open_existing_pinned_jbrsdk(&pin, artifact, &cache).unwrap_err());
    assert!(!cache.exists());
    fs::create_dir_all(cache.join("archives"))?;
    fs::create_dir(cache.join("installs"))?;
    fs::write(
        cache
            .join("archives")
            .join(archive_name(&artifact.sha512, artifact)),
        bytes,
    )?;
    drop(open_existing_pinned_jbrsdk(&pin, artifact, &cache).unwrap_err());
    assert_eq!(fs::read_dir(cache.join("installs"))?.count(), 0);
    assert!(!cache.join("locks").exists());
    Ok(())
}

#[test]
fn sealed_legacy_install_is_adopted_offline_and_live_paths_remain_usable() -> eyre::Result<()> {
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let artifact = &pin.artifacts[0];
    let root = tempfile::tempdir()?;
    let cache = root.path();
    let named = fixture_paths(cache, &pin);
    let old = JdkCachePaths::legacy(cache, artifact);
    let image =
        acquire_verified_pinned_jbrsdk_zip_with(&pin, artifact, cache, false, |_, stream| {
            stream.write_all(&bytes)?;
            Ok(())
        })?;
    drop(image);
    fs::rename(&named.archive, &old.archive)?;
    fs::rename(&named.home, &old.home)?;
    fs::rename(&named.seal, &old.seal)?;
    assert_eq!(
        JdkCachePaths::existing(cache, &pin, artifact)?.home,
        old.home
    );
    let live_java = File::open(old.home.join("bin/java.exe"))?;
    let migrated = acquire_verified_pinned_jbrsdk_zip_with(&pin, artifact, cache, true, |_, _| {
        panic!("legacy SDK must be reused offline")
    })?;
    assert_eq!(migrated.home(), named.home);
    assert_eq!(
        file_identity::file_identity(&live_java)?,
        file_identity::file_identity(&File::open(named.home.join("bin/java.exe"))?)?
    );
    assert_eq!(
        file_identity::file_identity(&File::open(&old.archive)?)?,
        file_identity::file_identity(&File::open(&named.archive)?)?
    );
    assert!(old.home.join("bin/java.exe").is_file());
    drop(migrated);
    audit_pinned_jbrsdk_zip(&pin, artifact, cache)?;
    Ok(())
}

#[test]
fn preexisting_non_directory_cache_component_is_rejected() {
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("archives"), b"not a directory").unwrap();
    let error =
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, _| {
            panic!("unsafe cache path must not fetch")
        })
        .unwrap_err();
    assert!(error.to_string().contains("not a real directory"));
    assert!(!root.path().join("installs").exists());
}

#[test]
fn preexisting_symlinked_cache_component_is_rejected_when_supported() {
    #[cfg(windows)]
    use std::os::windows::fs::symlink_dir;

    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    #[cfg(windows)]
    let link = symlink_dir(outside.path(), root.path().join("archives"));
    #[cfg(unix)]
    let link = std::os::unix::fs::symlink(outside.path(), root.path().join("archives"));
    if let Err(error) = link {
        #[cfg(windows)]
        if error.kind() == io::ErrorKind::PermissionDenied || error.raw_os_error() == Some(1314) {
            return; // Creating symlinks can require Developer Mode or a privilege.
        }
        panic!("failed to create test symlink: {error}");
    }
    let error =
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, _| {
            panic!("symlinked cache path must not fetch")
        })
        .unwrap_err();
    assert!(error.to_string().contains("not a real directory"));
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}
