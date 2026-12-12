use super::core_input_snapshot::CoreInputSnapshot;
use super::core_source_root::checked_core_root;
use super::open_core_file::open_core_file_with_len;
use super::open_core_file::read_core_file_with_len;
use super::render_core_input::is_java;
use super::selected_core_input::SelectedCoreInput;
use super::validate_output_path::validate_output_path;
use super::validate_output_path::validate_path_collisions;
use crate::sfm_template::Bindings;
use crate::source_projection::PreparedSource;
#[cfg(not(windows))]
use crate::source_projection::checked_path::checked_file;
use crate::source_projection::checked_path::is_reparse;
use crate::source_projection::core_file_inventory::CoreFileInventory;
use crate::source_projection::core_file_inventory::evaluate_file_directives;
#[cfg(windows)]
use crate::source_projection::core_input_leases::DirectoryLeases;
use crate::source_projection::projection_name::ProjectionName;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use rayon::prelude::*;
#[cfg(windows)]
use std::collections::HashSet;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use walkdir::WalkDir;

/// Discover same-path files and read file membership headers once for all contexts.
///
/// # Errors
///
/// Rejects a wrong core layout, reparse/symlink paths, nonregular source entries,
/// nonportable names, case aliases, or file/directory collisions.
#[tracing::instrument(
    target = "sfm_projection::source_projection::core_inputs",
    level = "info",
    skip_all,
    name = "oracle_discover_inputs"
)]
pub fn discover_core_source_files(core_root: &Path) -> Result<CoreFileInventory> {
    discover_inputs(core_root, None)
}

pub(in crate::source_projection) fn discover_inputs(
    core_root: &Path,
    mut capture: Option<&mut CoreInputSnapshot>,
) -> Result<CoreFileInventory> {
    let root = checked_core_root(core_root)?;
    if let Some(snapshot) = capture.as_deref_mut() {
        snapshot.bind_root(&root)?;
    }
    let mut inventory = CoreFileInventory::default();
    #[cfg(windows)]
    let mut directories = DirectoryLeases::default();
    #[cfg(windows)]
    let mut leased_parents = HashSet::new();
    let mut pending: Vec<(String, PathBuf)> = Vec::new();
    for entry in WalkDir::new(&root)
        .follow_links(false)
        .sort_by_file_name()
        .min_depth(1)
    {
        let entry = entry.wrap_err("cannot enumerate core source names")?;
        // WalkDir visits parents before children without following links. Check
        // each node once rather than rechecking its whole ancestry per leaf.
        // Windows enumeration already carries the entry's no-follow metadata;
        // reuse that fresh invocation data, not a second path lookup. Other
        // platforms still query symlink_metadata through WalkDir. Acquisition
        // independently validates the selected path and opens fresh file bytes.
        let metadata = entry.metadata()?;
        ensure!(
            !is_reparse(&metadata),
            "core source traverses a reparse point"
        );
        let relative = portable_path(entry.path().strip_prefix(&root)?)?;
        if metadata.is_dir() {
            validate_output_path(&relative)?;
        } else {
            ensure!(
                metadata.is_file(),
                "core source entry is not a regular file"
            );
            validate_output_path(&relative)?;
            #[cfg(windows)]
            let path = {
                let parent = relative.rsplit_once('/').map_or("", |(dir, _)| dir);
                if leased_parents.insert(parent.to_owned()) {
                    directories.prepare(&root, &relative)?
                } else {
                    root.join(&relative)
                }
            };
            #[cfg(not(windows))]
            let path = checked_file(&root, &relative)?;
            pending.push((relative, path));
        }
    }
    let capturing = capture.is_some();
    // DirectoryLeases remains live on the coordinator stack while workers read.
    let scanned = pending
        .into_par_iter()
        .map(|(relative, path)| {
            let (file, len) = open_core_file_with_len(&path, &relative)?;
            if capturing {
                let bytes = read_core_file_with_len(file, len, &relative)?;
                let (directives, is_text_template) =
                    CoreFileInventory::scan_file_metadata(&relative, bytes.as_slice())
                        .wrap_err_with(|| format!("cannot inspect project file `{relative}`"))?;
                Ok((relative, Some(bytes), directives, is_text_template))
            } else {
                let (directives, is_text_template) =
                    CoreFileInventory::scan_file_metadata(&relative, file)
                        .wrap_err_with(|| format!("cannot inspect project file `{relative}`"))?;
                Ok((relative, None, directives, is_text_template))
            }
        })
        .collect::<Result<Vec<_>>>()?;
    #[cfg(windows)]
    drop(directories);
    for (relative, bytes, directives, is_text_template) in scanned {
        inventory.record_discovered_file(relative.clone(), directives, is_text_template)?;
        if let (Some(snapshot), Some(bytes)) = (capture.as_deref_mut(), bytes) {
            let file = snapshot.insert(&relative, bytes)?;
            file.header = inventory.file_header(&relative).to_vec();
        }
    }
    validate_path_collisions(inventory.paths.iter().map(String::as_str), "core source")?;
    Ok(inventory)
}

fn portable_path(path: &Path) -> Result<String> {
    let parts = path
        .components()
        .map(|part| match part {
            Component::Normal(name) => name
                .to_str()
                .ok_or_else(|| eyre::eyre!("core path is not UTF-8")),
            _ => Err(eyre::eyre!("core path is not an exact relative path")),
        })
        .collect::<Result<Vec<_>>>()?;
    let path = parts.join("/");
    ProjectionName::validate(&path)?;
    Ok(path)
}

pub(super) fn validate_core_file_directives(
    prepared: &PreparedSource,
    selected: &SelectedCoreInput,
    path: &str,
    bindings: &Bindings,
) -> Result<bool> {
    let directives = match prepared {
        PreparedSource::Identity(_) => &[][..],
        PreparedSource::Template(template) => template.file_directives.as_slice(),
    };
    if selected.redirected
        || directives
            .iter()
            .any(|directive| directive.output.is_some())
    {
        let input = &selected.input;
        let decision = evaluate_file_directives(directives, bindings)?;
        ensure!(
            decision.output.unwrap_or(input) == path,
            "file path directives in `{input}` disagree with the selected output `{path}`"
        );
    }
    if let PreparedSource::Template(template) = prepared {
        ensure!(
            !template.base64_output || !is_java(path),
            "Java sources cannot use binary output encoding"
        );
        return Ok(template.base64_output);
    }
    Ok(false)
}
