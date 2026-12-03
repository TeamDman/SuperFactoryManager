use super::output_paths::inspect_output_parents;
use super::output_paths::is_reparse;
use super::projected_artifact::ProjectedArtifact;
use super::validate_artifacts::validate_catalog_output;
use crate::source_projection::core_inputs::open_nofollow;
use crate::source_projection::inputs::GENERATED_BANNER;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::io::ErrorKind;
use std::io::Read as _;
use std::path::Path;

/// Catalog projections have no prior-output manifest. Report only Java files
/// carrying our generated banner outside both selected and explicitly omitted paths.
pub(in crate::source_projection) fn stale_catalog_java(
    destination_root: &Path,
    artifacts: &BTreeMap<String, ProjectedArtifact>,
    omitted: &BTreeSet<String>,
) -> Result<Vec<String>> {
    let source = destination_root.join("src");
    if !source.try_exists()? {
        return Ok(Vec::new());
    }
    let mut stale = Vec::new();
    for entry in walkdir::WalkDir::new(&source).follow_links(false) {
        let entry = entry?;
        if !entry.file_type().is_file()
            || entry
                .path()
                .extension()
                .is_none_or(|extension| !extension.eq_ignore_ascii_case("java"))
        {
            continue;
        }
        let relative = entry.path().strip_prefix(destination_root)?;
        let relative = relative
            .to_str()
            .ok_or_else(|| eyre::eyre!("catalog Java path is not UTF-8"))?
            .replace('\\', "/");
        if artifacts.contains_key(&relative) || omitted.contains(&relative) {
            continue;
        }
        if has_generated_banner(entry.path())? {
            stale.push(relative);
        }
    }
    stale.sort();
    Ok(stale)
}

pub(in crate::source_projection) fn has_generated_banner(path: &Path) -> Result<bool> {
    let mut prefix = [0_u8; GENERATED_BANNER.len() + 3];
    let length = usize::try_from(io::copy(
        &mut open_nofollow(path)?.take(prefix.len() as u64),
        &mut prefix.as_mut_slice(),
    )?)?;
    let prefix = &prefix[..length];
    Ok(prefix
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(prefix)
        .starts_with(GENERATED_BANNER.as_bytes()))
}

/// Check only known output paths. Missing outputs need no file reads.
pub(in crate::source_projection) fn existing_omitted_outputs<'a>(
    root: &Path,
    omitted: impl IntoIterator<Item = &'a String>,
) -> Result<Vec<String>> {
    let mut existing = Vec::new();
    for path in omitted {
        validate_catalog_output(path)?;
        match fs::symlink_metadata(root.join(path)) {
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error)
                    .wrap_err_with(|| format!("cannot inspect omitted output '{path}'"));
            }
            Ok(metadata) => {
                inspect_output_parents(root, path)?;
                ensure!(
                    metadata.is_file() && !is_reparse(&metadata),
                    "omitted output '{path}' is not a regular file"
                );
                existing.push(path.clone());
            }
        }
    }
    Ok(existing)
}
