use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::checked_path::is_reparse;
use crate::source_projection::core_inputs::MAX_CORE_PROJECTION_BYTES;
use crate::source_projection::projection_name::ProjectionName;
use crate::source_projection::provenance::sha256;
use crate::source_projection::sync::ProjectedArtifact;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Component;
use std::path::Path;

const MAX_SOURCE_ENTRIES: usize = 131_072;

#[cfg_attr(
    feature = "tracy",
    tracing::instrument(
        target = "sfm_projection::source_projection::catalog_owned_project",
        name = "catalog.generated_inventory",
        level = "info",
        skip_all
    )
)]
pub(super) fn inspect_generated_sources(
    project_root: &Path,
    artifacts: &BTreeMap<String, ProjectedArtifact>,
) -> Result<BTreeSet<String>> {
    let project = checked_directory(project_root)?;
    let expected = artifacts
        .keys()
        .filter(|path| path.starts_with("src/"))
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut src_present = false;
    for entry in fs::read_dir(&project)? {
        let entry = entry?;
        if entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.eq_ignore_ascii_case("src"))
        {
            ensure!(
                entry.file_name() == "src",
                "catalog source root has a case alias"
            );
            src_present = true;
        }
    }
    if !src_present {
        ensure!(
            expected.is_empty(),
            "catalog generated source root is absent"
        );
        return Ok(BTreeSet::new());
    }
    let source = checked_directory(&project.join("src"))?;
    ensure!(
        source.starts_with(&project),
        "catalog source root escaped its project"
    );
    let mut paths = BTreeSet::new();
    let mut case_components = BTreeMap::new();
    let mut entries = 0_usize;
    // As with core-source discovery, enumerate top-down without following
    // links and check each entry's fresh metadata once. Rewalking the complete
    // ancestry per leaf does not make enumeration atomic. Selected file bytes
    // are independently acquired through the guarded reader above.
    for entry in walkdir::WalkDir::new(&source).follow_links(false) {
        let entry = entry?;
        if entry.path() == source {
            continue;
        }
        entries = entries
            .checked_add(1)
            .ok_or_else(|| eyre::eyre!("catalog source entry counter overflow"))?;
        ensure!(
            entries <= MAX_SOURCE_ENTRIES,
            "catalog generated source inventory exceeds its bounded entry limit"
        );
        let relative = portable_path(entry.path().strip_prefix(&project)?)?;
        ProjectionName::validate(&relative)?;
        let folded = relative.to_ascii_lowercase();
        if let Some(previous) = case_components.insert(folded, relative.clone()) {
            ensure!(
                previous == relative,
                "catalog source inventory contains case-only aliases"
            );
        }
        let metadata = entry.metadata()?;
        ensure!(
            !is_reparse(&metadata),
            "catalog source input is a reparse point: {relative}"
        );
        if !metadata.is_dir() {
            ensure!(
                metadata.is_file(),
                "catalog source input is not a regular file: {relative}"
            );
            ensure!(paths.insert(relative), "duplicate catalog source input");
        }
    }
    ensure!(
        paths == expected,
        "catalog source inventory contains missing or extra unowned source inputs; native directory scans are refused"
    );
    Ok(paths)
}

pub(super) fn inventory_digest(paths: &BTreeSet<String>) -> Result<String> {
    Ok(sha256(facet_json::to_string(paths)?.as_bytes()))
}

pub(super) fn add_budget(total: &mut u64, bytes: usize) -> Result<()> {
    *total = total
        .checked_add(bytes as u64)
        .ok_or_else(|| eyre::eyre!("catalog input byte budget overflow"))?;
    ensure!(
        *total <= MAX_CORE_PROJECTION_BYTES,
        "catalog input snapshot exceeds bounded byte budget"
    );
    Ok(())
}

pub(super) fn portable_path(path: &Path) -> Result<String> {
    path.components()
        .map(|part| match part {
            Component::Normal(name) => name
                .to_str()
                .map(str::to_owned)
                .ok_or_else(|| eyre::eyre!("catalog project path is not UTF-8")),
            _ => Err(eyre::eyre!(
                "catalog project path is not an exact relative path"
            )),
        })
        .collect::<Result<Vec<_>>>()
        .map(|parts| parts.join("/"))
}
