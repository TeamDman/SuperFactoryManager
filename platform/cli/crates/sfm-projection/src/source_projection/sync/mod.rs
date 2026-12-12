//! Deterministic, fail-closed writes for one projected source root.

mod applied_file;
mod apply_staged;
mod catalog_outputs;
mod catalog_projection_identity;
mod inspection;
mod output_paths;
mod projected_artifact;
mod projection_identity;
mod read_output;
mod sync_catalog_projection;
mod sync_identity;
mod sync_mode;
mod sync_projection;
mod sync_projection_outcome;
mod sync_report;
mod sync_selected;
#[cfg(test)]
mod tests;
mod validate_artifacts;
mod validate_previous_manifest;
mod validate_relative_path;

pub(super) use catalog_outputs::existing_omitted_outputs;
pub(super) use catalog_outputs::has_generated_banner;
pub(super) use catalog_outputs::stale_catalog_java;
pub use catalog_projection_identity::CatalogProjectionIdentity;
pub(super) use output_paths::inspect_output_parents;
pub(super) use output_paths::inspect_output_parents_cached;
pub(super) use output_paths::inspect_root;
pub use projected_artifact::ProjectedArtifact;
pub use projection_identity::ProjectionIdentity;
pub(super) use read_output::read_regular_file_if_present;
pub use sync_catalog_projection::sync_catalog_projection;
pub use sync_catalog_projection::sync_catalog_selection;
pub use sync_catalog_projection::sync_catalog_selection_with_dirty_policy;
pub use sync_mode::SyncMode;
pub use sync_projection::MANIFEST_FILE;
pub use sync_projection::sync_projection;
pub use sync_projection_outcome::SyncProjectionOutcome;
pub use sync_report::SyncReport;
pub use sync_selected::sync_selected;
pub use validate_artifacts::validate_catalog_artifacts;
pub(super) use validate_artifacts::validate_catalog_output;
