use super::super::catalog_owned_project::CatalogOwnedProject;
use super::super::checked_input_reader::CheckedInputReader;
use super::super::invocation_source_checks::InvocationSourceChecks;
#[cfg(any(test, feature = "test-fixtures"))]
use super::super::source_check_observation;
use super::CollectedCatalogProject;
use crate::source_projection::core_catalog::MAX_CATALOG_INPUT_BYTES;
use crate::source_projection::named_root::catalog_selection_root;
use crate::source_projection::preparation_progress::ProjectionPreparationPhase;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use crate::source_projection::sync::SyncMode;
use crate::source_projection::sync::SyncReport;
use crate::source_projection::sync::sync_catalog_selection;
use eyre::Result;
use eyre::ensure;
use std::path::Path;

impl CollectedCatalogProject {
    /// Apply the existing guarded development transaction using collected bytes.
    /// Release callers must use `check_current` instead. Fresh input checks bind
    /// profile validation, generation and returned ownership to one snapshot.
    ///
    /// # Errors
    /// Returns an error if the projection is not a development projection or if
    /// the authored snapshot, guarded sync, or ownership check fails.
    #[cfg(test)]
    pub fn prepare_development(self) -> Result<CatalogOwnedProject> {
        ensure!(
            self.identity.environment == ProjectionEnvironment::Dev,
            "development preparation cannot synchronize a release projection"
        );
        let phase = ProjectionPreparationPhase::start(
            &self.identity.projection_key,
            "development_preparation",
        );
        self.recheck_authored_snapshot()?;
        let root = catalog_selection_root(
            &self.loaded.repo_root,
            &self.loaded.catalog,
            &self.identity.projection_key,
            &self.artifacts,
            &self.selection.omitted_paths,
        )?;
        let sync_phase = ProjectionPreparationPhase::start(
            &self.identity.projection_key,
            "development_output_sync",
        );
        let report = sync_catalog_selection(
            &root,
            &self.identity,
            &self.artifacts,
            &self.selection.omitted_paths,
            SyncMode::Apply,
            Some(&self.source_inventory),
        )?;
        tracing::info!(
            target: "sfm_projection::source_projection::catalog_owned_project",
            projection_key = self.identity.projection_key,
            created_files = report.created.len(),
            updated_files = report.updated.len(),
            unchanged_files = report.unchanged.len(),
            "Development projection outputs synchronized"
        );
        sync_phase.complete();
        phase.complete();
        self.check_current()
    }

    /// Verify the existing projection once for the caller's invocation.
    ///
    /// # Errors
    /// Fails when the development project or its generated files are stale or invalid.
    pub fn check_current_development_invocation(self) -> Result<CatalogOwnedProject> {
        ensure!(
            self.identity.environment == ProjectionEnvironment::Dev,
            "expected a development projection"
        );
        let mut project = self.check_current()?;
        project.invocation_checks = Some(InvocationSourceChecks::VerifiedOnce);
        Ok(project)
    }

    /// Sync the projected files and retain the resulting source snapshot.
    ///
    /// # Errors
    /// Fails when the development project cannot be prepared or checked.
    pub fn prepare_development_invocation(
        self,
        skip_source_checks: bool,
    ) -> Result<CatalogOwnedProject> {
        ensure!(
            self.identity.environment == ProjectionEnvironment::Dev,
            "invocation source snapshots require a development projection"
        );
        let phase = ProjectionPreparationPhase::start(
            &self.identity.projection_key,
            "development_preparation",
        );
        let root = catalog_selection_root(
            &self.loaded.repo_root,
            &self.loaded.catalog,
            &self.identity.projection_key,
            &self.artifacts,
            &self.selection.omitted_paths,
        )?;
        let sync_phase = ProjectionPreparationPhase::start(
            &self.identity.projection_key,
            "development_output_sync",
        );
        let report = sync_catalog_selection(
            &root,
            &self.identity,
            &self.artifacts,
            &self.selection.omitted_paths,
            SyncMode::Apply,
            Some(&self.source_inventory),
        )?;
        tracing::info!(
            target: "sfm_projection::source_projection::catalog_owned_project",
            projection_key = self.identity.projection_key,
            created_files = report.created.len(),
            updated_files = report.updated.len(),
            unchanged_files = report.unchanged.len(),
            "Development projection outputs synchronized"
        );
        sync_phase.complete();
        phase.complete();
        let mut project = if skip_source_checks {
            ProjectionPreparationPhase::start(&self.identity.projection_key, "source_verification")
                .skip("--skip-source-checks requested");
            let source_inventory = self
                .artifacts
                .keys()
                .filter(|path| path.starts_with("src/"))
                .cloned()
                .collect();
            self.finish_ownership(
                &root,
                &source_inventory,
                "unverified_development_input_snapshot",
            )?
        } else {
            self.admit_after_development_sync(&root, &report)?
        };
        if skip_source_checks {
            project.invocation_checks = Some(InvocationSourceChecks::Skipped);
        }
        tracing::info!(
            target: "sfm_projection::source_projection::catalog_owned_project",
            projection_key = project.receipt.projection_key,
            phase = "admit_development_source_snapshot",
            status = if skip_source_checks {
                "skipped"
            } else {
                "verified_once"
            },
            skip_source_checks,
            "Development source snapshot admitted for this invocation"
        );
        Ok(project)
    }

    fn admit_after_development_sync(
        self,
        root: &Path,
        report: &SyncReport,
    ) -> Result<CatalogOwnedProject> {
        #[cfg(any(test, feature = "test-fixtures"))]
        source_check_observation::notify("check_current");
        let projection_key = self.identity.projection_key.clone();
        let phase = ProjectionPreparationPhase::start(&projection_key, "check_generated_ownership");
        self.validate_output_contract()?;
        let mut reader = CheckedInputReader::default();
        if !report.created.is_empty() || !report.updated.is_empty() {
            let written: Vec<(&str, &[u8])> = report
                .created
                .iter()
                .chain(report.updated.iter())
                .filter_map(|output| {
                    self.artifacts
                        .get(output)
                        .map(|artifact| (output.as_str(), artifact.output_bytes.as_slice()))
                })
                .collect();
            let mut read_phase = ProjectionPreparationPhase::start_with_totals(
                &self.identity.projection_key,
                "read_generated_outputs",
                written.len(),
                written.iter().map(|(_, bytes)| bytes.len() as u64).sum(),
            );
            reader.verify_expected(
                self.loaded.recheck_read_pool()?,
                root,
                &written,
                &mut read_phase,
                "catalog-owned generated output changed during check",
            )?;
            read_phase.complete();
        }
        let source_inventory = self.inspect_generated_inventory(root)?;
        phase.complete();
        #[cfg(any(test, feature = "test-fixtures"))]
        source_check_observation::notify("authored");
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
        let mut project = self.finish_ownership(
            root,
            &source_inventory,
            "read_only_selected_input_ownership_not_native_build",
        )?;
        project.invocation_checks = Some(InvocationSourceChecks::VerifiedOnce);
        Ok(project)
    }
}
