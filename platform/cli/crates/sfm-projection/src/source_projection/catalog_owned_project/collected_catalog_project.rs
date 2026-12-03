mod authored_snapshot;
mod development_preparation;
mod generated_ownership;
mod ownership_receipt;

use super::catalog_owned_project::CatalogOwnedProject;
use super::checked_input_reader::CheckedInputReader;
use super::invocation_source_checks::InvocationSourceChecks;
#[cfg(any(test, feature = "test-fixtures"))]
use super::source_check_observation;
use crate::source_projection::catalog_project_metadata::CatalogProjectMetadata;
use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::core_file_inventory::CoreFileInventory;
use crate::source_projection::core_inputs::BuildTargetMetadata;
use crate::source_projection::core_inputs::CORE_ROOT;
use crate::source_projection::core_inputs::CoreSelection;
use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;
use crate::source_projection::native_project_target::NativeProfileInputs;
use crate::source_projection::native_project_target::native_profile_inputs;
use crate::source_projection::preparation_progress::ProjectionPreparationPhase;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use crate::source_projection::sync::CatalogProjectionIdentity;
use crate::source_projection::sync::ProjectedArtifact;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::OnceLock;

/// Collected authored bytes have not yet established generated ownership.
/// Private fields prevent callers from substituting an arbitrary source map.
#[derive(Debug)]
pub struct CollectedCatalogProject {
    native_profile: OnceLock<Result<NativeProfileInputs, String>>,
    pub(super) loaded: Arc<CoreCatalog>,
    context: ProjectionContext,
    identity: CatalogProjectionIdentity,
    core: PathBuf,
    source_inventory: CoreFileInventory,
    pub(super) selection: CoreSelection,
    pub(super) artifacts: BTreeMap<String, ProjectedArtifact>,
}

/// Collect only the current core-owned catalog context and immutable bytes.
///
/// Callers validate the intended dependency interpretation before `check_current`;
/// this collector never parses, migrates or rewrites a toolchain lock schema.
///
/// # Errors
/// Rejects invalid catalog/features/core metadata, unsafe selected input paths,
/// oversized reads, invalid templates and incomplete standalone project inputs.
#[tracing::instrument(
    target = "sfm_projection::source_projection::catalog_owned_project",
    name = "catalog.collect",
    skip_all,
    fields(projection_key)
)]
pub fn collect_catalog_project(
    repo_root: &Path,
    invocation_dir: &Path,
    projection_key: &str,
) -> Result<CollectedCatalogProject> {
    let metadata = CatalogProjectMetadata::load(CoreCatalog::load(repo_root, invocation_dir)?)?;
    collect_catalog_project_from_metadata(&metadata, projection_key, true)
}

/// Internal collection for an invocation which performs its complete ownership
/// check after guarded development sync, rather than at intermediate stages.
///
/// # Errors
/// Returns an error if the catalog or projection cannot be collected or if the
/// projection is not a development projection.
#[cfg(test)]
pub fn collect_development_invocation(
    repo_root: &Path,
    invocation_dir: &Path,
    projection_key: &str,
) -> Result<CollectedCatalogProject> {
    let metadata = CatalogProjectMetadata::load(CoreCatalog::load(repo_root, invocation_dir)?)?;
    let collected = collect_catalog_project_from_metadata(&metadata, projection_key, false)?;
    ensure!(
        collected.environment() == ProjectionEnvironment::Dev,
        "invocation source snapshots require a development projection"
    );
    Ok(collected)
}

///
/// # Errors
/// Fails if the catalog cannot select or collect a valid project for the given key.
pub fn collect_catalog_project_from_metadata(
    metadata: &CatalogProjectMetadata,
    projection_key: &str,
    verify_collection: bool,
) -> Result<CollectedCatalogProject> {
    let phase = ProjectionPreparationPhase::start(projection_key, "collect_catalog_project");
    let loaded = &metadata.catalog;
    let context = loaded.context(projection_key)?;
    let identity = CatalogProjectionIdentity::from_catalog(&loaded.catalog, projection_key)?;
    tracing::info!(
        target: "sfm_projection::source_projection::catalog_owned_project",
        projection_key,
        catalog_entries = loaded.catalog.0.len(),
        registered_features = loaded.feature_registry.names().len(),
        "Projection catalog metadata validated"
    );
    let core = checked_directory(&loaded.repo_root.join(CORE_ROOT))?;
    let source_inventory = metadata.inventory.clone();
    let selection_phase =
        ProjectionPreparationPhase::start(projection_key, "select_projection_inputs");
    let selection = metadata.select(&context, &source_inventory)?;
    selection_phase.complete_with_counts(selection.inputs.len(), 0);
    let render_phase =
        ProjectionPreparationPhase::start(projection_key, "read_and_render_selected_inputs");
    let artifacts = metadata.render(&context, &selection)?;
    let source_bytes: u64 = artifacts
        .values()
        .map(|artifact| artifact.source_bytes.len() as u64)
        .sum();
    let output_bytes: u64 = artifacts
        .values()
        .map(|artifact| artifact.output_bytes.len() as u64)
        .sum();
    tracing::info!(
        target: "sfm_projection::source_projection::catalog_owned_project",
        projection_key,
        selected_files = artifacts.len(),
        source_bytes,
        output_bytes,
        "Selected projection inputs rendered"
    );
    render_phase.complete_with_counts(artifacts.len(), source_bytes + output_bytes);
    let collected = CollectedCatalogProject {
        native_profile: OnceLock::new(),
        loaded: Arc::clone(loaded),
        context,
        identity,
        core,
        source_inventory,
        selection,
        artifacts,
    };
    if verify_collection {
        collected.recheck_authored_snapshot()?;
    }
    phase.complete();
    Ok(collected)
}

impl CollectedCatalogProject {
    ///
    /// # Errors
    /// Fails when the projection has no native toolchain profile.
    pub fn native_profile(&self) -> Result<&NativeProfileInputs> {
        self.native_profile
            .get_or_init(|| {
                native_profile_inputs(self.artifacts(), self.identity(), NATIVE_DEPENDENCY_PROFILE)
                    .map_err(|error| format!("{error:#}"))
            })
            .as_ref()
            .map_err(|error| eyre::eyre!("{error}"))
    }

    pub fn environment(&self) -> ProjectionEnvironment {
        self.identity.environment
    }

    #[must_use]
    pub fn context(&self) -> &ProjectionContext {
        &self.context
    }

    #[must_use]
    pub fn identity(&self) -> &CatalogProjectionIdentity {
        &self.identity
    }

    #[must_use]
    pub fn build_target(&self) -> &BuildTargetMetadata {
        &self.selection.build_target
    }

    /// Borrow the immutable collected map for existing pure profile validation.
    #[must_use]
    pub fn artifacts(&self) -> &BTreeMap<String, ProjectedArtifact> {
        &self.artifacts
    }

    pub fn omitted_paths(&self) -> &BTreeSet<String> {
        &self.selection.omitted_paths
    }

    pub fn source_inventory(&self) -> &CoreFileInventory {
        &self.source_inventory
    }

    /// Read already-collected output bytes for early schema/profile validation.
    /// This does not claim that the generated project exists or is current.
    ///
    /// # Errors
    /// Rejects an output absent from this exact selected artifact set.
    pub fn output_bytes(&self, output: &str) -> Result<&[u8]> {
        Ok(&self
            .artifacts
            .get(output)
            .ok_or_else(|| eyre::eyre!("catalog does not select output `{output}`"))?
            .output_bytes)
    }

    /// Verify current named ownership without synchronizing or acquiring.
    ///
    /// # Errors
    /// Rejects changed authored inputs, invalid root policy, unowned source
    /// files/reparse points, stale/conflicting outputs and changed provenance.
    #[tracing::instrument(
        target = "sfm_projection::source_projection::catalog_owned_project",
        name = "catalog.check_current",
        skip_all
    )]
    pub fn check_current(self) -> Result<CatalogOwnedProject> {
        #[cfg(any(test, feature = "test-fixtures"))]
        source_check_observation::notify("check_current");
        let (project_root, source_inventory) = self.check_generated_files()?;
        self.finish_ownership(
            &project_root,
            &source_inventory,
            "read_only_selected_input_ownership_not_native_build",
        )
    }

    /// Admit a release invocation from the bytes already read and rendered.
    /// Verifies generated files once in parallel without hoarding per-file OS locks.
    ///
    /// # Errors
    /// Fails when the release projection or its generated project fails admission checks.
    pub fn admit_release_invocation(self) -> Result<CatalogOwnedProject> {
        ensure!(
            self.environment() == ProjectionEnvironment::Release,
            "release input admission requires a release projection"
        );
        let root = self.checked_project_root()?;
        #[cfg(any(test, feature = "test-fixtures"))]
        source_check_observation::notify("generated");
        let inventory = self.verify_generated_files(&root, &mut CheckedInputReader::default())?;
        let mut owned = self.finish_ownership(
            &root,
            &inventory,
            "read_only_selected_input_ownership_not_native_build",
        )?;
        owned.invocation_checks = Some(InvocationSourceChecks::VerifiedOnce);
        Ok(owned)
    }
}
