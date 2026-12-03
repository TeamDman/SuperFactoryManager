use super::super::audit_pinned_jbrsdk::audit_pinned_jbrsdk_zip;
use super::super::verified_pinned_jbrsdk::acquire_pinned_jbrsdk_zip_with;
use super::super::verified_pinned_jbrsdk::acquire_verified_pinned_jbrsdk_zip_with;
use super::fixtures::fixture_paths;
use super::fixtures::pin_for;
use super::fixtures::sdk_zip;
use std::fs;
use std::io::Write as _;

#[test]
fn verified_pinned_image_rechecks_exact_archive_and_install() {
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
    assert!(image.home().join("bin/java.exe").is_file());
    let expected_home = image.home().to_path_buf();
    assert_eq!(
        image
            .recheck_for(root.path(), &pin, &pin.artifacts[0])
            .unwrap(),
        expected_home.as_path()
    );
}

#[test]
fn verified_pinned_image_rejects_tampered_install() {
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
    let java = image.home().join("bin/java.exe");
    #[cfg(windows)]
    {
        assert!(fs::write(&java, b"tampered").is_err());
        assert!(fs::rename(&java, root.path().join("replaced-java.exe")).is_err());
        image
            .recheck_for(root.path(), &pin, &pin.artifacts[0])
            .unwrap();
        drop(image);
        fs::write(&java, b"tampered").unwrap();
        assert!(audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).is_err());
    }
    #[cfg(not(windows))]
    {
        fs::write(&java, b"tampered").unwrap();
        image
            .recheck_for(root.path(), &pin, &pin.artifacts[0])
            .unwrap();
        assert!(audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).is_err());
    }
}

#[test]
fn verified_pinned_image_rejects_wrong_root_and_pin() {
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let root = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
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
    drop(
        image
            .recheck_for(other.path(), &pin, &pin.artifacts[0])
            .unwrap_err(),
    );
    let mut wrong_pin = pin.clone();
    wrong_pin.build = "b1367.23".to_owned();
    drop(
        image
            .recheck_for(root.path(), &wrong_pin, &pin.artifacts[0])
            .unwrap_err(),
    );
}

#[test]
fn verified_zip_publishes_once_and_offline_reuses_exact_cache() {
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let root = tempfile::tempdir().unwrap();
    let home =
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, file| {
            file.write_all(&bytes)?;
            Ok(())
        })
        .unwrap();
    assert_eq!(
        home.file_name().expect("installation key"),
        fixture_paths(root.path(), &pin).home.file_name().unwrap()
    );
    assert_eq!(fs::read(home.join("bin/java.exe")).unwrap(), b"java");
    let reused =
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), true, |_, _| {
            panic!("offline cache hit must not fetch")
        })
        .unwrap();
    assert_eq!(reused, home);
}

#[test]
fn missing_seal_requires_full_revalidation_before_reuse() {
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let root = tempfile::tempdir().unwrap();
    let home =
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, file| {
            file.write_all(&bytes)?;
            Ok(())
        })
        .unwrap();
    let seal = fixture_paths(root.path(), &pin).seal;
    assert!(seal.is_file());
    fs::remove_file(seal).unwrap();
    fs::write(home.join("bin/java.exe"), b"altered").unwrap();
    drop(
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), true, |_, _| {
            panic!("offline reuse must not fetch")
        })
        .unwrap_err(),
    );
}

#[test]
fn sealed_reuse_rejects_missing_required_file_and_changed_pin() {
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let root = tempfile::tempdir().unwrap();
    let home =
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, file| {
            file.write_all(&bytes)?;
            Ok(())
        })
        .unwrap();
    let mut changed = pin.clone();
    changed.build = "different".to_owned();
    drop(
        acquire_pinned_jbrsdk_zip_with(&changed, &pin.artifacts[0], root.path(), true, |_, _| {
            panic!("wrong pin must not fetch")
        })
        .unwrap_err(),
    );
    fs::remove_file(home.join("lib/modules")).unwrap();
    drop(
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), true, |_, _| {
            panic!("incomplete install must not fetch")
        })
        .unwrap_err(),
    );
}
