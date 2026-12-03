use super::super::BuildSnapshotReceipt;
use super::super::owned_paths::canonical_directory;
use crate::jdk::ResolvedJava;
use eyre::Result;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::build_snapshot_receipt) fn java(root: &Path) -> ResolvedJava {
    ResolvedJava {
        executable: root.join("sdk/bin/java"),
        home: Some(root.join("sdk")),
        version_output: "JetBrains Runtime 17 fixture".to_owned(),
        major_version: 17,
        selection: "fixture".to_owned(),
        pin_url: None,
        pin_sha512: None,
    }
}

pub(in crate::jar_build::build_snapshot_receipt) fn project(
    root: &Path,
    name: &str,
) -> Result<(PathBuf, PathBuf)> {
    let minecraft = root.join(name);
    let cache = minecraft.join("build/sfm-toolchain/native-project/fixture");
    fs::create_dir_all(cache.join("project/classes/example"))?;
    fs::create_dir_all(cache.join("project/staged-resources/empty"))?;
    fs::write(
        cache.join("project/classes/example/Main.class"),
        b"main class fixture",
    )?;
    fs::write(
        cache.join("project/staged-resources/config.txt"),
        b"main resource",
    )?;
    Ok((
        canonical_directory(&minecraft)?,
        canonical_directory(&cache)?,
    ))
}

pub(super) fn publish(minecraft: &Path, cache: &Path) -> Result<BuildSnapshotReceipt> {
    BuildSnapshotReceipt::publish(
        minecraft,
        cache,
        "1.19.2",
        &java(minecraft),
        &cache.join("project"),
        "sdk-fixture",
    )
}
