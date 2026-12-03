//! Core-owned membership and project-file selection for named projections.
//!
//! Each canonical template owns its output path, inclusion guards and body.
//! The catalog supplies the Minecraft version and enabled features for those guards.

mod build_target_metadata;
mod collect_core_artifacts;
mod core_input_budget;
mod core_input_snapshot;
mod core_project_inputs;
mod core_selection;
mod core_source_root;
mod discover_core_source_files;
mod open_core_file;
mod render_core_input;
mod select_core_inputs;
mod selected_core_input;
mod snapshot_input;
mod target_context;
#[cfg(test)]
pub(super) mod tests;
mod validate_collected_project;
mod validate_output_path;
mod validated_core_inputs;

pub use build_target_metadata::BuildTargetMetadata;
pub use build_target_metadata::expected_build_target;
pub use collect_core_artifacts::collect_core_artifacts;
pub(super) use collect_core_artifacts::collect_core_artifacts_from_files;
#[cfg(test)]
pub(super) use collect_core_artifacts::collect_core_artifacts_with_snapshot;
pub(super) use collect_core_artifacts::collect_core_output_bytes;
pub use collect_core_artifacts::prepare_core_artifacts;
pub use core_input_budget::MAX_CORE_FILE_BYTES;
pub use core_input_budget::MAX_CORE_PROJECTION_BYTES;
pub(super) use core_input_budget::add_to_budget;
pub(super) use core_input_snapshot::CoreInputSnapshot;
pub use core_project_inputs::CoreProjectInputs;
pub use core_selection::CoreSelection;
pub use core_source_root::CORE_ROOT;
pub use core_source_root::authored_input_path;
pub use core_source_root::authored_input_selector;
pub(super) use core_source_root::checked_core_root;
pub use discover_core_source_files::discover_core_source_files;
pub(super) use discover_core_source_files::discover_inputs;
pub(super) use open_core_file::open_core_file;
pub(super) use open_core_file::open_nofollow;
pub use render_core_input::render_core_input;
pub(super) use render_core_input::render_snapshot_output_bytes;
pub use select_core_inputs::select_core_inputs;
pub use selected_core_input::SelectedCoreInput;
pub(super) use snapshot_input::SnapshotInput;
pub(super) use validate_collected_project::validate_collected_project;
pub use validate_collected_project::validate_collection_selection;
pub use validate_output_path::validate_output_path;
pub(super) use validated_core_inputs::ValidatedCoreInputs;
