use super::super::checked_input_reader::CheckedInputReader;
use super::super::generated_source_inventory::inspect_generated_sources;
#[cfg(any(test, feature = "test-fixtures"))]
use super::super::source_check_observation;
use super::CollectedCatalogProject;
use crate::source_projection::core_catalog::MAX_CATALOG_INPUT_BYTES;
use crate::source_projection::named_root::catalog_projection_root;
use crate::source_projection::preparation_progress::ProjectionPreparationPhase;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use crate::source_projection::sync::existing_omitted_outputs;
use crate::source_projection::sync::validate_catalog_artifacts;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

impl CollectedCatalogProject {
    /// Compare current generated files and their membership with the authored snapshot.
    pub(in crate::source_projection) fn check_generated_files(
        &self,
    ) -> Result<(PathBuf, BTreeSet<String>)> {
        let project_root = self.checked_project_root()?;
        let inventory = self.check_generated_snapshot(&project_root)?;
        // Lightweight single-file check on projections.json; skip re-walking all
        // 2,000+ core template files that were just read into memory.
        #[cfg(any(test, feature = "test-fixtures"))]
        source_check_observation::notify("authored");
        let mut reader = CheckedInputReader::default();
        ensure!(
            reader
                .read(
                    &self.loaded.repo_root,
                    CATALOG_PATH,
                    MAX_CATALOG_INPUT_BYTES
                )?
                .as_slice()
                == self.loaded.catalog_bytes(),
            "catalog authored metadata or source inventory changed during collection"
        );
        Ok((project_root, inventory))
    }

    /// Compare the current generated tree with this capture, without issuing ownership evidence.
    ///
    /// # Errors
    /// Fails when generated files differ from the expected snapshot or cannot be read safely.
    pub fn check_generated_snapshot(&self, project_root: &Path) -> Result<BTreeSet<String>> {
        self.verify_generated_files(project_root, &mut CheckedInputReader::default())
    }

    pub(super) fn checked_project_root(&self) -> Result<PathBuf> {
        catalog_projection_root(
            &self.loaded.repo_root,
            &self.loaded.catalog,
            &self.identity.projection_key,
            &self.artifacts,
        )
    }

    pub(super) fn verify_generated_files(
        &self,
        project_root: &Path,
        reader: &mut CheckedInputReader,
    ) -> Result<BTreeSet<String>> {
        let projection_key = self.identity.projection_key.clone();
        let phase = ProjectionPreparationPhase::start(&projection_key, "check_generated_ownership");
        self.validate_output_contract()?;
        let outputs = self
            .artifacts
            .iter()
            .map(|(output, artifact)| (output.as_str(), artifact.output_bytes.as_slice()))
            .collect::<Vec<_>>();
        let mut read_phase = ProjectionPreparationPhase::start_with_totals(
            &self.identity.projection_key,
            "read_generated_outputs",
            outputs.len(),
            outputs.iter().map(|(_, bytes)| bytes.len() as u64).sum(),
        );
        reader.verify_expected(
            self.loaded.recheck_read_pool()?,
            project_root,
            &outputs,
            &mut read_phase,
            "catalog-owned generated output changed during check",
        )?;
        read_phase.complete();
        let source_inventory = self.inspect_generated_inventory(project_root)?;
        phase.complete();
        Ok(source_inventory)
    }

    pub(in crate::source_projection::catalog_owned_project) fn inspect_generated_inventory(
        &self,
        root: &Path,
    ) -> Result<BTreeSet<String>> {
        let outside_source = self
            .selection
            .omitted_paths
            .iter()
            .filter(|path| !path.starts_with("src/"));
        let present = existing_omitted_outputs(root, outside_source)?;
        ensure!(
            present.is_empty(),
            "catalog project contains omitted outputs: [{}]",
            present.join(", ")
        );
        inspect_generated_sources(root, &self.artifacts)
    }

    // Ownership already performs bounded reads of every output below. Calling
    // sync(Check) as well would read the entire generated project twice without
    // establishing a lock or a stronger snapshot. Keep its pure contract checks,
    // and let the ownership read pass verify the current bytes and path types.
    pub(in crate::source_projection::catalog_owned_project) fn validate_output_contract(
        &self,
    ) -> Result<()> {
        validate_catalog_artifacts(&self.artifacts)?;
        self.identity.validate()
    }
}
