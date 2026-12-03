use super::cache_filesystem::is_real_dir;
use super::cache_filesystem::is_real_file;
use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn locate_jdk_home(payload: &Path, artifact: &JdkArtifactV4) -> eyre::Result<PathBuf> {
    if has_jdk_executables(payload, artifact) {
        return Ok(payload.to_path_buf());
    }
    let children = fs::read_dir(payload)?.collect::<Result<Vec<_>, _>>()?;
    if children.len() == 1 && children[0].file_type()?.is_dir() {
        let home = children[0].path();
        if has_jdk_executables(&home, artifact) {
            return Ok(home);
        }
    }
    eyre::bail!("JBRSDK ZIP does not contain a single SDK home with java and javac");
}

pub(super) fn has_jdk_executables(home: &Path, artifact: &JdkArtifactV4) -> bool {
    let suffix = if artifact.platform.starts_with("windows-") {
        ".exe"
    } else {
        ""
    };
    is_real_dir(&home.join("bin"))
        && is_real_file(&home.join("bin").join(format!("java{suffix}")))
        && is_real_file(&home.join("bin").join(format!("javac{suffix}")))
}
