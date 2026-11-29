use crate::gradle_inputs::source_exclude_list_path;
use eyre::Context as _;
use std::fs;
use std::path::Path;

///
/// # Errors
/// Returns an error if the version's source-exclude list cannot be read.
pub fn read_version_source_excludes(
    minecraft_dir: &Path,
    minecraft_version: &str,
    source_set: &str,
) -> eyre::Result<Vec<String>> {
    let path = source_exclude_list_path(minecraft_dir, minecraft_version, source_set)?;
    if !path.try_exists()? {
        return Ok(Vec::new());
    }
    let excludes_text =
        fs::read_to_string(&path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    Ok(excludes_text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.replace('\\', "/"))
        .collect())
}

#[must_use]
pub fn is_excluded_java_source(relative: &str, excludes: &[String]) -> bool {
    excludes.iter().any(|exclude| {
        if let Some(prefix) = exclude.strip_suffix("/**") {
            relative.starts_with(prefix)
        } else if Path::new(exclude)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("java"))
        {
            relative == exclude
        } else {
            relative == exclude || relative.starts_with(&format!("{exclude}/"))
        }
    })
}
