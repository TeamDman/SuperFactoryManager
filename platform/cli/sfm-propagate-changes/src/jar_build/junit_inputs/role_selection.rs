use super::Path;
use super::PreflightReport;
use super::configuration::Configuration;
use super::identity;
use super::read_input;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::core_catalog::MAX_CATALOG_INPUT_BYTES;
use crate::source_projection::core_features::FEATURE_DEFINITIONS_PATH;
use crate::source_projection::core_file_inventory::CoreFileInventory;
use crate::source_projection::core_inputs::CORE_ROOT;
use crate::source_projection::core_inputs::CoreProjectInputs;
use crate::source_projection::core_inputs::CoreSelection;
use crate::source_projection::core_inputs::select_core_inputs;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use crate::source_projection::sfm_repo_path::SfmRepoPath;
use std::collections::BTreeSet;
use std::iter::once;

#[derive(Debug)]
pub(super) struct RoleSelection {
    catalog: CoreCatalog,
    metadata: CoreProjectInputs,
    metadata_sha256: String,
    inventory: CoreFileInventory,
}

impl RoleSelection {
    pub(super) fn load(
        report: &mut PreflightReport,
        repo: &Path,
        config: &Configuration,
    ) -> eyre::Result<Self> {
        let repo_root = SfmRepoPath::try_from(repo)?;
        let catalog_raw = read_input(report, &repo_root, CATALOG_PATH, MAX_CATALOG_INPUT_BYTES)?;
        let features_raw = read_input(
            report,
            &repo_root,
            FEATURE_DEFINITIONS_PATH,
            MAX_CATALOG_INPUT_BYTES,
        )?;
        let catalog = CoreCatalog::from_captured_metadata(repo_root, catalog_raw, features_raw)?;
        let metadata = CoreProjectInputs::for_catalog(&catalog)?;
        let core_prefix = format!("{CORE_ROOT}/");
        let core_paths = config
            .targets
            .iter()
            .flat_map(|recipe| &recipe.role_input_hashes)
            .filter_map(|role| role.path.strip_prefix(core_prefix.as_str()))
            .map(str::to_owned)
            .chain(once("sfm-toolchain.lock.json".to_owned()))
            .collect::<BTreeSet<_>>();
        let mut inventory = CoreFileInventory::default();
        for relative in core_paths {
            crate::source_projection::core_inputs::validate_output_path(&relative)?;
            let bytes = read_input(
                report,
                &catalog.repo_root,
                &format!("{CORE_ROOT}/{relative}"),
                super::MAX_METADATA_BYTES,
            )?;
            inventory.discover_file(relative, bytes.as_slice())?;
        }
        Ok(Self {
            catalog,
            metadata,
            metadata_sha256: identity(&inventory)?,
            inventory,
        })
    }

    pub(super) fn for_target(
        &self,
        target: &str,
    ) -> eyre::Result<(ProjectionContext, CoreSelection, String)> {
        let context = self.catalog.context(&format!("sfm-4.35.0/mc-{target}"))?;
        let selection = select_core_inputs(&self.metadata, &context, &self.inventory)?;
        let selection_identity = identity(&(
            self.catalog.catalog_sha256().to_owned(),
            self.catalog.feature_definitions_sha256().to_owned(),
            self.metadata_sha256.clone(),
            identity(&context)?,
        ))?;
        Ok((context, selection, selection_identity))
    }
}
