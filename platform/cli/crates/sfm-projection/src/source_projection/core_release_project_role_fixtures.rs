//! Test-only projected lockfile and properties helpers from the actual selector and collector.
//! No Git fallback, generated-output reads, writes or dependency acquisition.

use super::core_catalog::CoreCatalog;
use super::core_file_inventory::CoreFileInventory;
use super::core_inputs::CORE_ROOT;
use super::core_inputs::CoreProjectInputs;
use super::core_inputs::MAX_CORE_FILE_BYTES;
use super::core_inputs::render_core_input;
use super::projection_definition::SUPPORTED_TARGETS;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
#[cfg(test)]
use sfm_core::gradle_dot_properties_file_content::GradleDotPropertiesFileContent;
#[cfg(test)]
use sfm_core::sfm_gradle_dot_properties_file_content::SfmGradleDotPropertiesFileContent;
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

fn workspace_repository() -> Result<&'static Path> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .ok_or_else(|| eyre::eyre!("projection fixture crate is outside the repository"))
}

/// The real schema-4 lock template is shared by all catalog entries.
///
/// # Panics
/// Panics when the checked-in fixture or requested target is invalid.
#[must_use]
pub fn projected_test_lock(target: &str, _schema: u8) -> &'static [u8] {
    static LOCKS: OnceLock<BTreeMap<String, Vec<u8>>> = OnceLock::new();
    let locks = LOCKS.get_or_init(|| {
        load_projected_test_locks()
            .unwrap_or_else(|error| panic!("prepare projected lock fixtures: {error:#}"))
    });
    &locks[target]
}

fn load_projected_test_locks() -> Result<BTreeMap<String, Vec<u8>>> {
    let repo = workspace_repository()?;
    let catalog = CoreCatalog::load(repo, repo)?;
    let metadata = CoreProjectInputs::for_catalog(&catalog)?;
    let output = "sfm-toolchain.lock.json";
    let inventory = CoreFileInventory::discover_paths(&repo.join(CORE_ROOT), [output.to_owned()])?;
    let source = read_bounded(&repo.join(CORE_ROOT).join(output), MAX_CORE_FILE_BYTES)?;
    let mut locks = BTreeMap::new();
    for (target, _) in SUPPORTED_TARGETS {
        let context = catalog.context(&format!("sfm-4.35.0/mc-{target}"))?;
        let selection = super::core_inputs::select_core_inputs(&metadata, &context, &inventory)?;
        let artifact =
            render_core_input(output, &selection.inputs[output], source.clone(), &context)?;
        locks.insert(target.to_owned(), artifact.output_bytes);
    }
    Ok(locks)
}

#[cfg(test)]
fn all_project_properties() -> eyre::Result<BTreeMap<String, Vec<u8>>> {
    let repo = workspace_repository()?;
    let catalog = CoreCatalog::load(repo, repo)?;
    let metadata = CoreProjectInputs::for_catalog(&catalog)?;
    let output = "gradle.properties";
    let inventory = CoreFileInventory::discover_paths(&repo.join(CORE_ROOT), [output.to_owned()])?;
    let source = read_bounded(&repo.join(CORE_ROOT).join(output), MAX_CORE_FILE_BYTES)?;
    catalog
        .catalog
        .0
        .keys()
        .map(|key| {
            let context = catalog.context(key)?;
            let selection =
                super::core_inputs::select_core_inputs(&metadata, &context, &inventory)?;
            let artifact =
                render_core_input(output, &selection.inputs[output], source.clone(), &context)?;
            Ok((key.clone(), artifact.output_bytes))
        })
        .collect()
}

#[test]
fn gradle_dot_properties_file_content_accepts_all_projections() -> eyre::Result<()> {
    for (key, bytes) in all_project_properties()? {
        let properties = GradleDotPropertiesFileContent::from_bytes(&bytes)
            .map_err(|error| eyre::eyre!("{key}: {error}"))?;
        assert_eq!(properties.mod_id.as_str(), "sfm");
        assert_eq!(
            properties.mod_description.as_str(),
            "Adds a certain magical factory manager to the game.\nAutomation is within your grasp!"
        );
    }
    Ok(())
}

#[test]
fn sfm_gradle_dot_properties_file_content_accepts_all_projections() -> eyre::Result<()> {
    for (key, bytes) in all_project_properties()? {
        SfmGradleDotPropertiesFileContent::from_bytes(&bytes)
            .map_err(|error| eyre::eyre!("{key}: {error}"))?;
    }
    Ok(())
}

/// Callers resolve the file against their checked repository/core boundary.
pub(super) fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    ensure!(
        limit > 0 && limit <= MAX_CORE_FILE_BYTES,
        "invalid bounded fixture read limit"
    );
    let file = fs::File::open(path).wrap_err_with(|| format!("cannot open {}", path.display()))?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && metadata.len() <= limit,
        "fixture file is not regular or exceeds its {limit}-byte limit"
    );
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= limit,
        "fixture grew beyond its read limit"
    );
    Ok(bytes)
}
