mod source_projection;
pub use source_projection::ProjectionName;
pub use source_projection::action_services;
pub use source_projection::catalog_owned_project;
pub use source_projection::catalog_project_metadata;
pub use source_projection::checked_path;
pub use source_projection::context;
pub use source_projection::core_catalog;
pub use source_projection::core_features;
pub use source_projection::core_file_inventory;
#[cfg(any(windows, target_os = "linux"))]
pub use source_projection::core_input_leases;
pub use source_projection::core_inputs;
pub use source_projection::core_network_layout;
#[cfg(any(test, feature = "test-fixtures"))]
pub use source_projection::core_release_project_role_fixtures;
pub use source_projection::inputs;
#[cfg(any(test, feature = "test-fixtures"))]
pub use source_projection::legacy_test_fixture;
pub use source_projection::localization_audit;
pub use source_projection::manifest;
pub use source_projection::manifestation;
pub use source_projection::named_root;
pub use source_projection::native_project_target;
pub use source_projection::oracle_bindings;
pub use source_projection::oracle_compare;
pub use source_projection::oracle_git;
pub use source_projection::preparation_progress;
pub use source_projection::projection_check_result;
pub use source_projection::projection_definition;
pub use source_projection::projection_definitions;
pub use source_projection::projection_environment;
pub use source_projection::projection_name;
pub use source_projection::projection_pattern;
pub use source_projection::projections_document;
pub use source_projection::provenance;
pub use source_projection::reference_annotations;
pub use source_projection::reference_associations;
pub use source_projection::registry_metadata;
#[cfg(any(windows, target_os = "linux"))]
pub use source_projection::release_input_observation;
pub use source_projection::release_jar_absence;
pub use source_projection::render_java_source;
pub use source_projection::selection;
pub use source_projection::sfm_projection_feature_registry;
pub use source_projection::sfm_repo_path;
pub use source_projection::simplify;
pub use source_projection::source_reference;
pub use source_projection::source_reference_kind;
pub use source_projection::sync;
pub use source_projection::variant_consolidation;
pub use source_projection::verify_matrix;
pub mod source_audit;

use sfm_core::branch_targets;
use sfm_core::cancellation;
use sfm_core::duration_watchdog;
#[cfg(test)]
use sfm_core::git_fixture;
use sfm_core::git_read;
use sfm_core::mod_version;
use sfm_core::paths;
use sfm_core::sfm_template;
use sfm_core::terminal_hyperlink;
use sfm_core::terminal_output;
use sfm_lockfile::toolchain_lockfile_schema;
