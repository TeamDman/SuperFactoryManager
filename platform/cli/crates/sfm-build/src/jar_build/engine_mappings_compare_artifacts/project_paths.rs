use eyre::Context as _;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn canonicalize_lenient(path: &Path) -> eyre::Result<PathBuf> {
    if path.exists() {
        return dunce::canonicalize(path)
            .wrap_err_with(|| format!("Failed to canonicalize {}", path.display()));
    }

    let parent = path
        .parent()
        .ok_or_else(|| eyre::eyre!("Path has no parent: {}", path.display()))?;
    let canonical_parent = if parent.exists() {
        dunce::canonicalize(parent)
            .wrap_err_with(|| format!("Failed to canonicalize {}", parent.display()))?
    } else {
        canonicalize_lenient(parent)?
    };
    let file_name = path
        .file_name()
        .ok_or_else(|| eyre::eyre!("Path has no file name: {}", path.display()))?;
    Ok(canonical_parent.join(file_name))
}

pub(in crate::jar_build::engine) fn relative_zip_name(
    root: &Path,
    path: &Path,
) -> eyre::Result<String> {
    let relative = path
        .strip_prefix(root)
        .wrap_err_with(|| format!("{} is not under {}", path.display(), root.display()))?;
    Ok(relative.to_string_lossy().replace('\\', "/"))
}

pub(in crate::jar_build::engine) fn gradle_output_jar_path(
    minecraft_dir: &Path,
    mod_name: &str,
    minecraft_version: &str,
    mod_version: &str,
) -> PathBuf {
    minecraft_dir.join("build").join("libs").join(format!(
        "{mod_name}-MC{minecraft_version}-{mod_version}.jar"
    ))
}

pub(in crate::jar_build::engine) fn rust_output_jar_path(
    minecraft_dir: &Path,
    mod_name: &str,
    minecraft_version: &str,
    mod_version: &str,
) -> PathBuf {
    minecraft_dir.join("build").join("libs").join(format!(
        "{mod_name}-MC{minecraft_version}-{mod_version}-rust.jar"
    ))
}
