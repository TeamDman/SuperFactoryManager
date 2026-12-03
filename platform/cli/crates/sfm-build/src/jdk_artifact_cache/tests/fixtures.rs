use super::super::JdkCachePaths;
#[cfg(target_os = "linux")]
use super::super::linux_tar;
use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
use sha2::Digest as _;
use sha2::Sha512;
use std::io::Cursor;
use std::io::Write as _;
use std::path::Path;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

pub(in crate::jdk_artifact_cache) fn fixture_paths(root: &Path, pin: &JdkPinV4) -> JdkCachePaths {
    JdkCachePaths::new(root, pin, &pin.artifacts[0]).unwrap()
}

pub(super) fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, contents) in entries {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(contents).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

pub(super) fn sdk_zip() -> Vec<u8> {
    zip_bytes(&[
        ("sdk/bin/java.exe", b"java"),
        ("sdk/bin/javac.exe", b"javac"),
        ("sdk/lib/modules", b"runtime modules"),
    ])
}

pub(in crate::jdk_artifact_cache) fn pin_for(bytes: &[u8]) -> JdkPinV4 {
    JdkPinV4 {
        major: 17,
        vendor: "JetBrains".to_owned(),
        version: "17.0.14".to_owned(),
        build: "b1367.22".to_owned(),
        flavor: "jbrsdk".to_owned(),
        artifacts: vec![JdkArtifactV4 {
            platform: "windows-x64".to_owned(),
            url: "https://cache-redirector.jetbrains.com/intellij-jbr/jbrsdk-17.0.14-windows-x64-b1367.22.zip".to_owned(),
            sha512: format!("{:x}", Sha512::digest(bytes)),
        }],
    }
}

#[cfg(target_os = "linux")]
pub(in crate::jdk_artifact_cache) fn sdk_tar() -> Vec<u8> {
    linux_tar::fixture(true)
}

#[cfg(target_os = "linux")]
pub(crate) fn sdk_tar_test_fixture() -> Vec<u8> {
    linux_tar::fixture(true)
}
