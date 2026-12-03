use eyre::Context as _;
use sfm_core::gradle_inputs::java_toolchain_script_path;
use std::fs;
use std::path::Path;

pub(super) fn read_java_release(
    minecraft_dir: &Path,
    minecraft_version: &str,
) -> eyre::Result<String> {
    let path = java_toolchain_script_path(minecraft_dir, minecraft_version)?;
    let input =
        fs::read_to_string(&path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    let marker = "JavaLanguageVersion.of(";
    let start = input
        .find(marker)
        .ok_or_else(|| eyre::eyre!("{} does not declare JavaLanguageVersion.of", path.display()))?
        + marker.len();
    let tail = &input[start..];
    let end = tail.find(')').ok_or_else(|| {
        eyre::eyre!(
            "{} has an unterminated Java language version",
            path.display()
        )
    })?;
    let release = tail[..end].trim();
    if release.is_empty() || !release.chars().all(|character| character.is_ascii_digit()) {
        eyre::bail!(
            "{} has invalid Java language version `{release}`",
            path.display()
        );
    }
    Ok(release.to_owned())
}
