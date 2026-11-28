//! Test-only projected lockfile and properties helpers from the actual selector and collector.
//! No Git fallback, generated-output reads, writes or dependency acquisition.

use super::core_catalog::CoreCatalog;
use super::core_file_inventory::CoreFileInventory;
use super::core_inputs::CORE_ROOT;
use super::core_inputs::CoreProjectInputs;
use super::core_inputs::MAX_CORE_FILE_BYTES;
use super::core_inputs::render_core_input;
use super::core_slice_test_support::read_bounded;
use super::projection_definition::SUPPORTED_TARGETS;
use std::collections::BTreeMap;
use std::sync::OnceLock;

fn workspace_repository() -> &'static std::path::Path {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("CLI test crate must be below repository")
}

/// The real schema-4 lock template is shared by all catalog entries.
pub(crate) fn projected_test_lock(target: &str, _schema: u8) -> &'static [u8] {
    static LOCKS: OnceLock<BTreeMap<String, Vec<u8>>> = OnceLock::new();
    let locks = LOCKS.get_or_init(|| {
        let repo = workspace_repository();
        let catalog = CoreCatalog::load(repo, repo).expect("load lock fixture catalog");
        let metadata = CoreProjectInputs::for_catalog(&catalog).expect("load target metadata");
        let output = "sfm-toolchain.lock.json";
        let inventory =
            CoreFileInventory::discover_paths(&repo.join(CORE_ROOT), [output.to_owned()])
                .expect("discover canonical lock");
        let source = read_bounded(&repo.join(CORE_ROOT).join(output), MAX_CORE_FILE_BYTES)
            .expect("read canonical lock");
        let mut locks = BTreeMap::new();
        for (target, _) in SUPPORTED_TARGETS {
            let context = catalog
                .context(&format!("sfm-4.35.0/mc-{target}"))
                .expect("resolve fixture projection");
            let selection =
                super::core_inputs::select_core_inputs(&metadata, &context, &inventory)
                    .expect("select canonical lock");
            let artifact =
                render_core_input(output, &selection.inputs[output], source.clone(), &context)
                    .expect("render target lock");
            locks.insert(target.to_owned(), artifact.output_bytes);
        }
        locks
    });
    &locks[target]
}

pub(crate) fn all_project_properties() -> eyre::Result<BTreeMap<String, Vec<u8>>> {
    let repo = workspace_repository();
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
