use super::super::gradle_properties::read_properties;
use super::super::gradle_properties::required_property;
use super::super::project_paths::gradle_output_jar_path;
use super::super::project_paths::rust_output_jar_path;
use super::normalize_jar::read_normalized_jar;
use crate::jar_build::engine::ChangedEntry;
use crate::jar_build::engine::ComparePaths;
use crate::jar_build::engine::JarCompareReport;
use crate::jar_build::engine::ManifestCompare;
use eyre::Context as _;
use std::collections::BTreeSet;
use std::path::Path;

#[cfg(test)]
pub(in crate::jar_build::engine) fn resolve_compare_paths(
    worktree: &Path,
    gradle_jar: Option<&Path>,
    rust_jar: Option<&Path>,
) -> eyre::Result<ComparePaths> {
    resolve_compare_paths_in_minecraft_dir(
        &worktree.join("platform/minecraft"),
        gradle_jar,
        rust_jar,
    )
}

pub(in crate::jar_build::engine) fn resolve_compare_paths_in_minecraft_dir(
    minecraft_dir: &Path,
    gradle_jar: Option<&Path>,
    rust_jar: Option<&Path>,
) -> eyre::Result<ComparePaths> {
    if let (Some(gradle_jar), Some(rust_jar)) = (gradle_jar, rust_jar) {
        return Ok(ComparePaths {
            gradle_jar: gradle_jar.to_owned(),
            rust_jar: rust_jar.to_owned(),
        });
    }
    let properties = read_properties(&minecraft_dir.join("gradle.properties")).wrap_err(
        "JAR path defaults require a version-branch or projection project. To compare explicit artifacts, supply both --gradle-jar and --rust-jar",
    )?;
    let minecraft_version = required_property(&properties, "minecraft_version")?;
    let mod_name = required_property(&properties, "mod_name")?;
    let mod_version = required_property(&properties, "mod_version")?;

    Ok(ComparePaths {
        gradle_jar: gradle_jar.map_or_else(
            || gradle_output_jar_path(minecraft_dir, mod_name, minecraft_version, mod_version),
            Path::to_path_buf,
        ),
        rust_jar: rust_jar.map_or_else(
            || rust_output_jar_path(minecraft_dir, mod_name, minecraft_version, mod_version),
            Path::to_path_buf,
        ),
    })
}

pub(in crate::jar_build::engine) fn compare_jars(
    gradle_jar: &Path,
    rust_jar: &Path,
    strict_manifest: bool,
) -> eyre::Result<JarCompareReport> {
    let gradle = read_normalized_jar(gradle_jar, strict_manifest)?;
    let rust = read_normalized_jar(rust_jar, strict_manifest)?;

    let gradle_names: BTreeSet<String> = gradle.entries.keys().cloned().collect();
    let rust_names: BTreeSet<String> = rust.entries.keys().cloned().collect();

    let missing_entries: Vec<String> = gradle_names.difference(&rust_names).cloned().collect();
    let extra_entries: Vec<String> = rust_names.difference(&gradle_names).cloned().collect();
    let common_entries: Vec<String> = gradle_names.intersection(&rust_names).cloned().collect();

    let changed_entries = common_entries
        .iter()
        .filter_map(|path| {
            let gradle_hash = gradle.entries.get(path)?;
            let rust_hash = rust.entries.get(path)?;
            (gradle_hash != rust_hash).then(|| ChangedEntry {
                path: path.clone(),
                gradle_hash: *gradle_hash,
                rust_hash: *rust_hash,
            })
        })
        .collect::<Vec<_>>();

    let manifest_compared = gradle.manifest_hash.is_some() || rust.manifest_hash.is_some();
    let manifest_changed = gradle.manifest_hash != rust.manifest_hash;
    let manifest = ManifestCompare {
        compared: manifest_compared,
        changed: manifest_changed,
        ignored_implementation_timestamp: !strict_manifest,
        gradle_hash: gradle.manifest_hash,
        rust_hash: rust.manifest_hash,
    };

    let matches = missing_entries.is_empty()
        && extra_entries.is_empty()
        && changed_entries.is_empty()
        && !manifest.changed;

    Ok(JarCompareReport {
        gradle_jar: gradle_jar.to_path_buf(),
        rust_jar: rust_jar.to_path_buf(),
        strict_manifest,
        matches,
        total_gradle_entries: gradle.total_entries,
        total_rust_entries: rust.total_entries,
        compared_entries: common_entries.len() + usize::from(manifest_compared),
        missing_entries,
        extra_entries,
        changed_entries,
        manifest,
    })
}
