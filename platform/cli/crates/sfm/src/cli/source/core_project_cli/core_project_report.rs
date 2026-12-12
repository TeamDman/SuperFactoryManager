use super::CoreProjectSelectionArgs;
use super::core_artifact_report::CoreArtifactReport;
use super::core_artifact_report::artifact_reports;
use super::generation_policy::GenerationPolicy;
use super::generation_validation_status::GenerationValidationStatus;
use eyre::Result;
use facet::Facet;
use sfm_core::cancellation::CancellationToken;
use sfm_projection::catalog_owned_project::collect_catalog_project_from_metadata;
use sfm_projection::catalog_project_metadata::CatalogProjectMetadata;
use sfm_projection::core_catalog::CoreCatalog;
use sfm_projection::named_root::catalog_selection_root;
use sfm_projection::projection_environment::ProjectionEnvironment;
use sfm_projection::sync::SyncMode;
use sfm_projection::sync::SyncReport;
use sfm_projection::sync::sync_catalog_selection_with_dirty_policy;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Facet)]
pub(super) struct CoreProjectReport {
    schema: String,
    scope: String,
    operation: String,
    projection_key: String,
    target_id: String,
    minecraft_version: String,
    pub(super) environment: String,
    pub(super) context_identity: String,
    pub(super) project_dir: String,
    pub(super) catalog_sha256: String,
    pub(super) feature_definitions_sha256: String,
    pub(super) authored_source_inventory_sha256: String,
    enabled_features: Vec<String>,
    omitted_source_paths: Vec<String>,
    pub(super) artifacts: BTreeMap<String, CoreArtifactReport>,
    pub(super) created: Vec<String>,
    updated: Vec<String>,
    pub(super) removed: Vec<String>,
    pub(super) unchanged: Vec<String>,
    manifest_changed: bool,
    pub(super) writes_performed: bool,
    pub(super) compilation: GenerationValidationStatus,
    pub(super) release_compatibility: GenerationValidationStatus,
}

#[expect(
    clippy::option_option,
    clippy::ref_option,
    reason = "Borrow the CLI's absent/bare/scoped --allow-dirty override without changing its three-state contract"
)]
#[tracing::instrument(
    level = "info",
    skip_all,
    name = "core_project_report",
    fields(projection = %args.projection, operation)
)]
pub(super) fn project_report(
    args: &CoreProjectSelectionArgs,
    policy: GenerationPolicy,
    operation: &str,
    allow_dirty: &Option<Option<String>>,
    cancellation: &CancellationToken,
    invocation_dir: &Path,
) -> Result<CoreProjectReport> {
    cancellation.bail_if_cancelled()?;
    let metadata = CatalogProjectMetadata::load(CoreCatalog::load(args.root()?, invocation_dir)?)?;
    let loaded = &metadata.catalog;
    let entry = loaded.catalog.entry(&args.projection)?;
    let mode = match policy {
        GenerationPolicy::Requested(mode) => mode,
        GenerationPolicy::CheckSnapshot => SyncMode::Check,
        GenerationPolicy::BuildRun => match entry.environment {
            ProjectionEnvironment::Release => SyncMode::Check,
            ProjectionEnvironment::Dev => SyncMode::Apply,
        },
    };
    let collected = collect_catalog_project_from_metadata(&metadata, &args.projection, false)?;
    cancellation.bail_if_cancelled()?;
    let artifacts = collected.artifacts();
    let omitted = collected.omitted_paths();
    let inventory = collected.source_inventory();
    let identity = collected.identity();
    let root = catalog_selection_root(
        &loaded.repo_root,
        &loaded.catalog,
        &args.projection,
        artifacts,
        omitted,
    )?;
    let sync = if matches!(policy, GenerationPolicy::CheckSnapshot) {
        collected.check_generated_snapshot(&root)?;
        SyncReport {
            unchanged: artifacts.keys().cloned().collect(),
            ..SyncReport::default()
        }
    } else {
        // The writer repeats conflict checks before replacing generated files.
        sync_catalog_selection_with_dirty_policy(
            &root,
            identity,
            artifacts,
            omitted,
            mode,
            Some(inventory),
            allow_dirty,
        )?
    };
    let mut enabled_features = entry.features.clone();
    enabled_features.sort();
    Ok(CoreProjectReport {
        schema: "sfm:core_project_generation@2".to_owned(),
        scope: "core_owned_source_generation_not_compilation_or_release_acceptance".to_owned(),
        operation: operation.to_owned(),
        projection_key: args.projection.clone(),
        target_id: identity.target_id.clone(),
        minecraft_version: entry.minecraft_version.clone(),
        environment: entry.environment.as_str().to_owned(),
        context_identity: identity.context_identity.clone(),
        project_dir: loaded
            .catalog
            .project_dir(&args.projection)?
            .to_string_lossy()
            .replace('\\', "/"),
        catalog_sha256: loaded.catalog_sha256().to_owned(),
        feature_definitions_sha256: loaded.feature_definitions_sha256().to_owned(),
        authored_source_inventory_sha256: inventory.identity()?,
        enabled_features,
        omitted_source_paths: omitted.iter().cloned().collect(),
        artifacts: {
            #[cfg(feature = "tracy")]
            let _span = tracing::info_span!("core_artifact_reports").entered();
            artifact_reports(&metadata, artifacts)?
        },
        writes_performed: sync.needs_write()
            && matches!(mode, SyncMode::Apply | SyncMode::Reconcile),
        created: sync.created,
        updated: sync.updated,
        removed: sync.removed,
        unchanged: sync.unchanged,
        manifest_changed: sync.manifest_changed,
        compilation: GenerationValidationStatus::NotPerformed,
        release_compatibility: GenerationValidationStatus::NotPerformed,
    })
}
