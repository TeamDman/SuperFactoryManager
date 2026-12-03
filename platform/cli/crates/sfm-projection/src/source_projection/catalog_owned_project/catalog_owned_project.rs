use super::catalog_owned_input::CatalogOwnedInput;
use super::catalog_owned_project_receipt::CatalogOwnedProjectReceipt;
use super::checked_input_reader::CheckedInputReader;
use super::collected_catalog_project::CollectedCatalogProject;
use super::generated_source_inventory::inventory_digest;
use super::invocation_source_checks::InvocationSourceChecks;
#[cfg(any(test, feature = "test-fixtures"))]
use super::recheck_observation;
use super::selected_template_mode::selected_template_mode;
#[cfg(any(test, feature = "test-fixtures"))]
use super::source_check_observation;
use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::core_inputs::BuildTargetMetadata;
use crate::source_projection::named_root::catalog_projection_root;
use crate::source_projection::native_project_target::NativeProfileInputs;
use crate::source_projection::preparation_progress::ProjectionPreparationPhase;
use crate::source_projection::projection_name::ProjectionName;
use crate::source_projection::provenance::sha256;
#[cfg(any(windows, target_os = "linux"))]
use crate::source_projection::release_input_observation::ReleaseInputObservation;
use crate::source_projection::sync::CatalogProjectionIdentity;
use crate::source_projection::sync::ProjectedArtifact;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Retained selected bytes and their ownership evidence. Independent callers
/// recheck before effects; the development CLI may retain an invocation snapshot.
#[derive(Debug)]
pub struct CatalogOwnedProject {
    pub(super) collected: CollectedCatalogProject,
    pub(super) project_root: PathBuf,
    pub(super) receipt: CatalogOwnedProjectReceipt,
    pub(super) ownership_identity: OnceLock<Result<String, String>>,
    pub(super) invocation_checks: Option<InvocationSourceChecks>,
    #[cfg(any(windows, target_os = "linux"))]
    pub(super) release_observation: Option<ReleaseInputObservation>,
}

impl CatalogOwnedProject {
    ///
    /// # Errors
    /// Fails when the projection has no native toolchain profile.
    pub fn native_profile(&self) -> Result<&NativeProfileInputs> {
        self.collected.native_profile()
    }

    pub fn context(&self) -> &ProjectionContext {
        self.collected.context()
    }

    #[must_use]
    pub fn receipt(&self) -> &CatalogOwnedProjectReceipt {
        &self.receipt
    }
    #[must_use]
    pub fn repo_root(&self) -> &Path {
        &self.collected.loaded.repo_root
    }
    #[must_use]
    pub fn project_root(&self) -> &Path {
        &self.project_root
    }
    #[must_use]
    pub fn identity(&self) -> &CatalogProjectionIdentity {
        self.collected.identity()
    }
    #[must_use]
    pub fn build_target(&self) -> &BuildTargetMetadata {
        self.collected.build_target()
    }

    pub fn artifacts(&self) -> &BTreeMap<String, ProjectedArtifact> {
        &self.collected.artifacts
    }

    #[must_use]
    pub fn has_feature(&self, feature: &str) -> bool {
        self.collected.context().features.get(feature) == Some(&true)
    }

    /// Borrow only an exact selected generated output and its authored source.
    ///
    /// # Errors
    /// Rejects any unselected output; no path-based filesystem fallback exists.
    pub fn selected_input(&self, output: &str) -> Result<CatalogOwnedInput<'_>> {
        let (path, artifact) = self
            .collected
            .artifacts
            .get_key_value(output)
            .ok_or_else(|| eyre::eyre!("catalog project does not select `{output}`"))?;
        Ok(CatalogOwnedInput {
            output_path: path,
            artifact,
            receipt: self
                .receipt
                .files
                .get(path)
                .ok_or_else(|| eyre::eyre!("missing selected file receipt: {path}"))?,
            declared_template: selected_template_mode(&self.collected.selection, path)?,
        })
    }

    /// Borrow the exact admitted selected map without reading current files.
    /// Callers cannot promote an arbitrary path or substitute byte buffers.
    ///
    /// # Errors
    /// Fails when a retained input is missing from the selected projection.
    pub fn retained_selected_inputs(&self) -> Result<Vec<CatalogOwnedInput<'_>>> {
        self.collected
            .artifacts
            .keys()
            .map(|output| self.selected_input(output))
            .collect()
    }

    /// Resolve a reviewed authored role only through its selected output.
    ///
    /// # Errors
    /// Rejects an unselected/ambiguous source path or any rendered byte change.
    /// Matching a raw authored file hash alone does not establish selection.
    pub fn exact_authored_input(&self, source_path: &str) -> Result<CatalogOwnedInput<'_>> {
        let input = self.authored_input(source_path)?;
        input.require_exact_copy()?;
        Ok(input)
    }

    /// Resolve one selected authored input without allowing arbitrary file reads.
    /// Rendering policy remains the responsibility of the role-specific caller.
    ///
    /// # Errors
    /// Rejects unsafe, unselected or ambiguous authored paths.
    pub fn authored_input(&self, source_path: &str) -> Result<CatalogOwnedInput<'_>> {
        ProjectionName::validate(source_path)?;
        let mut matches = self
            .collected
            .artifacts
            .iter()
            .filter(|(_, artifact)| artifact.source_path == source_path);
        let (output, _) = matches
            .next()
            .ok_or_else(|| eyre::eyre!("reviewed authored role is not selected: {source_path}"))?;
        ensure!(
            matches.next().is_none(),
            "reviewed authored role has ambiguous selected outputs: {source_path}"
        );
        self.selected_input(output)
    }

    /// Hash portable ownership evidence, without a cache or dependency policy.
    ///
    /// # Errors
    /// Returns an error if the typed receipt cannot be serialized.
    pub fn ownership_identity(&self) -> Result<String> {
        self.ownership_identity
            .get_or_init(|| {
                facet_json::to_string(&self.receipt)
                    .map(|json| sha256(json.as_bytes()))
                    .map_err(|error| error.to_string())
            })
            .as_ref()
            .cloned()
            .map_err(|error| eyre::eyre!("{error}"))
    }

    /// Liveness admission for callers that hold per-producer locks. Independent
    /// owners may install the source read pool during a recheck; invocation
    /// checks do not. `Some(Skipped)` is included, so this is not freshness proof.
    #[cfg(any(windows, test))]
    pub fn uses_invocation_source_checks(&self) -> bool {
        self.invocation_checks.is_some()
    }

    /// Reuse only an internally admitted CLI snapshot. Public recheck remains
    /// strict, and independently collected owners always take that path.
    ///
    /// # Errors
    /// Fails if any invocation input changed or cannot be checked.
    pub fn recheck_for_invocation(&self) -> Result<()> {
        if let Some(observed) = self.release_input_observation() {
            return observed;
        }
        let Some(policy) = self.invocation_checks else {
            return self.recheck();
        };
        ensure!(
            checked_directory(self.project_root())? == self.project_root
                && checked_directory(self.repo_root())? == self.repo_root(),
            "development invocation project root changed"
        );
        let skipped = matches!(policy, InvocationSourceChecks::Skipped);
        tracing::info!(
            target: "sfm_projection::source_projection::catalog_owned_project",
            projection_key = self.receipt.projection_key,
            phase = "recheck_development_source_snapshot",
            status = if skipped { "skipped" } else { "reused" },
            source_validation = if skipped { "skipped" } else { "verified_once" },
            skip_source_checks = skipped,
            "Reusing retained development source snapshot"
        );
        Ok(())
    }

    pub fn release_input_observation(&self) -> Option<Result<()>> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.release_observation
                .as_ref()
                .map(ReleaseInputObservation::check)
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            None
        }
    }

    /// Recheck exact input/owner/output bytes before a later preparation gate.
    ///
    /// # Errors
    /// Rejects changed input bytes, catalog context, policy, source membership
    /// or provenance. This does not hold a filesystem lock across effects.
    #[tracing::instrument(
        target = "sfm_projection::source_projection::catalog_owned_project",
        name = "catalog.recheck",
        skip_all
    )]
    pub fn recheck(&self) -> Result<()> {
        #[cfg(any(test, feature = "test-fixtures"))]
        source_check_observation::notify("recheck");
        #[cfg(any(test, feature = "test-fixtures"))]
        recheck_observation::notify(self);
        // Rendering is deterministic for these exact retained input bytes.
        // Re-read content and membership, never trust mtimes or skip effects'
        // rechecks, but do not parse/render the same full tree at every launch.
        let mut phase = ProjectionPreparationPhase::start_with_totals(
            &self.receipt.projection_key,
            "recheck_generated_inputs",
            self.artifacts().len(),
            self.artifacts()
                .values()
                .map(|artifact| artifact.output_bytes.len() as u64)
                .sum(),
        );
        let root = catalog_projection_root(
            self.repo_root(),
            &self.collected.loaded.catalog,
            &self.receipt.projection_key,
            &self.collected.artifacts,
        )?;
        ensure!(
            checked_directory(&root)? == self.project_root,
            "checked catalog project root changed"
        );
        self.collected.validate_output_contract()?;
        let mut reader = CheckedInputReader::default();
        let outputs = self
            .artifacts()
            .iter()
            .map(|(output, artifact)| (output.as_str(), artifact.output_bytes.as_slice()))
            .collect::<Vec<_>>();
        reader.verify_expected(
            self.collected.loaded.recheck_read_pool()?,
            &root,
            &outputs,
            &mut phase,
            "checked catalog generated output changed",
        )?;
        // This method has no filesystem writes or external callbacks between
        // observations. Check authored content and membership once at exit;
        // duplicate entry scans do not make the filesystem snapshot atomic.
        self.collected.recheck_authored_snapshot()?;
        ensure!(
            inventory_digest(&self.collected.inspect_generated_inventory(&root)?)?
                == self.receipt.generated_source_inventory_sha256,
            "checked catalog generated membership changed during recheck"
        );
        phase.complete();
        Ok(())
    }
}
