use super::super::verified_pinned_jbrsdk::acquire_pinned_jbrsdk_zip_with;
use super::fixtures::fixture_paths;
use super::fixtures::pin_for;
use super::fixtures::sdk_zip;
use super::fixtures::zip_bytes;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jdk::JdkSource;
use crate::jdk::resolve_java_for_lockfile;
use crate::jdk::select_jdk_source;
use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
use std::env;
use std::fs;
use std::fs::File;
use std::io;
use std::io::Write as _;
use std::path::PathBuf;
use std::slice;

#[test]
fn offline_missing_zip_never_fetches_or_publishes() {
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let root = tempfile::tempdir().unwrap();
    let error =
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), true, |_, _| {
            panic!("offline mode must not fetch")
        })
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("offline mode forbids downloading")
    );
    assert!(!fixture_paths(root.path(), &pin).archive.exists());
}

#[test]
fn corrupt_download_and_cached_archive_fail_closed() {
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let root = tempfile::tempdir().unwrap();
    let error =
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, file| {
            file.write_all(b"wrong archive")?;
            Ok(())
        })
        .unwrap_err();
    assert!(error.to_string().contains("SHA-512 mismatch"));
    let archive = fixture_paths(root.path(), &pin).archive;
    assert!(!archive.exists());
    fs::write(&archive, b"corrupt cache").unwrap();
    let error =
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, _| {
            panic!("corrupt cache must fail, not silently refetch")
        })
        .unwrap_err();
    assert!(error.to_string().contains("SHA-512 mismatch"));
    assert!(!fixture_paths(root.path(), &pin).home.exists());
}

#[test]
fn unsafe_zip_does_not_publish_partial_installation() {
    for name in [
        "../escape",
        "sdk/../../escape",
        "sdk/C:/escape",
        "sdk/bin/CON",
    ] {
        let bytes = zip_bytes(&[
            ("sdk/bin/java.exe", b"java"),
            ("sdk/bin/javac.exe", b"javac"),
            (name, b"bad"),
        ]);
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let error = acquire_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, file| {
                file.write_all(&bytes)?;
                Ok(())
            },
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("Unsafe JBRSDK ZIP path"),
            "{error:?}"
        );
        assert!(!fixture_paths(root.path(), &pin).home.exists());
    }
}

#[test]
fn missing_platform_and_tarball_do_not_float_to_another_artifact() {
    let bytes = sdk_zip();
    let mut pin = pin_for(&bytes);
    let pins = vec![pin.clone()];
    assert!(
        select_jdk_source(None, Some(&pins), 17, "linux-x64")
            .unwrap_err()
            .to_string()
            .contains("No Java 17 JBRSDK artifact is pinned")
    );
    let JdkSource::Pinned { .. } = select_jdk_source(None, Some(&pins), 17, "windows-x64").unwrap()
    else {
        panic!("expected exact Windows artifact")
    };
    pin.artifacts[0].url = pin.artifacts[0].url.replace(".zip", ".tar.gz");
    let root = tempfile::tempdir().unwrap();
    let error =
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, _| {
            panic!("unsupported tarball must not fetch")
        })
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("tar.gz acquisition is not supported")
    );
}

#[test]
#[ignore = "requires a separately downloaded, checksum-verified official JBRSDK17 ZIP"]
fn official_jbrsdk17_zip_round_trips_through_cache() {
    let source = env::var_os("SFM_JBRSDK17_ZIP_TEST_ARCHIVE")
        .map(PathBuf::from)
        .expect("set SFM_JBRSDK17_ZIP_TEST_ARCHIVE to the official ZIP path");
    let pin = JdkPinV4 {
        major: 17,
        vendor: "JetBrains".to_owned(),
        version: "17.0.14".to_owned(),
        build: "b1367.22".to_owned(),
        flavor: "jbrsdk".to_owned(),
        artifacts: vec![JdkArtifactV4 {
            platform: "windows-x64".to_owned(),
            url: "https://cache-redirector.jetbrains.com/intellij-jbr/jbrsdk-17.0.14-windows-x64-b1367.22.zip".to_owned(),
            sha512: "3b5101101a46778c5b1cc572adef03bffceb338284d4e03d2fe70a72fb52fb2e1ee1d2e1c0b548c86e9092f776d3ca910669326531d1a5f8ab4521ad1b6d868c".to_owned(),
        }],
    };
    let root = tempfile::tempdir().unwrap();
    let home = acquire_pinned_jbrsdk_zip_with(
        &pin,
        &pin.artifacts[0],
        root.path(),
        false,
        |_, destination| {
            io::copy(&mut File::open(&source)?, destination)?;
            Ok(())
        },
    )
    .unwrap();
    assert!(home.join("bin/java.exe").is_file());
    assert!(home.join("bin/javac.exe").is_file());
    let resolved = resolve_java_for_lockfile(
        &MinecraftToolchainEnvironment::default(),
        None,
        Some(slice::from_ref(&pin)),
        17,
        root.path(),
        true,
    )
    .unwrap();
    assert_eq!(resolved.major_version, 17);
    assert!(resolved.version_output.contains("JBR-17.0.14+1-1367.22"));
    assert_eq!(resolved.selection, "lockfile-pin");
    assert_eq!(
        resolved.pin_url.as_deref(),
        Some(pin.artifacts[0].url.as_str())
    );
    assert_eq!(
        resolved.pin_sha512.as_deref(),
        Some(pin.artifacts[0].sha512.as_str())
    );
}
