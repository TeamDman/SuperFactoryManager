use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::JavaPlan;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::LoaderToolchainPlan;
use eyre::Context as _;
use sfm_core::gradle_inputs::java_toolchain_script_path;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use tracing::instrument;

#[instrument(target = ENGINE_TRACE_TARGET, level = "info", skip_all, fields(minecraft_version = %minecraft_version))]
pub(in crate::jar_build::engine) fn read_java_toolchain_release(
    minecraft_dir: &Path,
    minecraft_version: &str,
) -> eyre::Result<u32> {
    let path = java_toolchain_script_path(minecraft_dir, minecraft_version)?;
    let content =
        fs::read_to_string(&path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    let start = content.find("JavaLanguageVersion.of(").ok_or_else(|| {
        eyre::eyre!(
            "Could not find JavaLanguageVersion.of(...) in {}",
            path.display()
        )
    })? + "JavaLanguageVersion.of(".len();
    let end = content[start..]
        .find(')')
        .ok_or_else(|| eyre::eyre!("Could not parse Java toolchain in {}", path.display()))?
        + start;
    content[start..end]
        .trim()
        .parse()
        .wrap_err_with(|| format!("Could not parse Java release from {}", path.display()))
}

#[instrument(target = ENGINE_TRACE_TARGET, level = "info", skip_all, fields(loader_toolchain = ?loader_toolchain.kind, java_release = %java_release))]
pub(in crate::jar_build::engine) fn required_java_runtime_major(
    loader_toolchain: &LoaderToolchainPlan,
    java_release: u32,
) -> u32 {
    if loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        java_release.max(21)
    } else {
        java_release
    }
}

pub(in crate::jar_build::engine) fn javac_executable(java: &JavaPlan) -> PathBuf {
    java.home.as_ref().map_or_else(
        || {
            if cfg!(windows) {
                PathBuf::from("javac.exe")
            } else {
                PathBuf::from("javac")
            }
        },
        |home| {
            home.join("bin")
                .join(if cfg!(windows) { "javac.exe" } else { "javac" })
        },
    )
}
