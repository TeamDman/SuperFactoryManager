use super::super::checked_input_reader::CheckedInputReader;
use super::super::recheck_issue_declarations::recheck_issue_declarations;
#[cfg(any(test, feature = "test-fixtures"))]
use super::super::source_check_observation;
use super::CollectedCatalogProject;
use crate::source_projection::core_catalog::MAX_CATALOG_INPUT_BYTES;
use crate::source_projection::core_inputs::MAX_CORE_FILE_BYTES;
use crate::source_projection::core_inputs::discover_core_source_files;
use crate::source_projection::preparation_progress::ProjectionPreparationPhase;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use eyre::Result;
use eyre::ensure;

impl CollectedCatalogProject {
    #[tracing::instrument(
        target = "sfm_projection::source_projection::catalog_owned_project",
        name = "catalog.recheck_authored",
        skip_all
    )]
    pub(in crate::source_projection::catalog_owned_project) fn recheck_authored_snapshot(
        &self,
    ) -> Result<()> {
        #[cfg(any(test, feature = "test-fixtures"))]
        source_check_observation::notify("authored");
        let mut phase = ProjectionPreparationPhase::start_with_totals(
            &self.identity.projection_key,
            "recheck_authored_inputs",
            self.artifacts.len(),
            self.artifacts
                .values()
                .map(|artifact| artifact.source_bytes.len() as u64)
                .sum(),
        );
        let mut reader = CheckedInputReader::default();
        ensure!(
            reader
                .read(
                    &self.loaded.repo_root,
                    CATALOG_PATH,
                    MAX_CATALOG_INPUT_BYTES
                )?
                .as_slice()
                == self.loaded.catalog_bytes()
                && discover_core_source_files(&self.core)? == self.source_inventory,
            "catalog authored metadata or source inventory changed during collection"
        );
        recheck_issue_declarations(&self.artifacts, |path| {
            reader.read(&self.loaded.repo_root, path, MAX_CORE_FILE_BYTES)
        })?;
        let inputs = self
            .artifacts
            .values()
            .map(|artifact| {
                (
                    artifact.source_path.as_str(),
                    artifact.source_bytes.as_slice(),
                )
            })
            .collect::<Vec<_>>();
        reader.verify_expected(
            self.loaded.recheck_read_pool()?,
            &self.loaded.repo_root,
            &inputs,
            &mut phase,
            "selected core-owned source bytes changed",
        )?;
        phase.complete();
        Ok(())
    }
}
