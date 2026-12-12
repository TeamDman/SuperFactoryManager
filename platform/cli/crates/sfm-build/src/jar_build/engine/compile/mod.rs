#[cfg(windows)]
mod audit_managed_remaps;
mod authenticated_download;
mod build_project_identity;
#[cfg(windows)]
mod check_development_forge_cache;
mod development_build_report;
mod development_neoform_source;
mod development_project;
#[cfg(windows)]
mod forge_recipe_inputs;
mod json_optional_branch_name;
mod named_compile;
mod named_compile_options;
mod named_compile_sdk;
#[cfg(all(test, any(windows, target_os = "linux")))]
mod named_neoform_producer_tests;
mod named_nfrt_compile;
mod named_pinned_sdk;
mod native_planning_options;
mod neoform_compile_source;
mod sdk_availability;
mod selected_source_cache;

#[cfg(windows)]
pub use audit_managed_remaps::audit_managed_remaps;
pub(super) use authenticated_download::acquire_authenticated_child;
pub(super) use authenticated_download::acquire_authenticated_child_bytes;
pub(super) use authenticated_download::acquire_named_frozen_download;
#[cfg(all(test, windows))]
pub(super) use authenticated_download::acquire_named_frozen_download_verified;
pub(super) use authenticated_download::download_compile_child;
pub(super) use authenticated_download::read_named_authenticated_file;
pub(super) use authenticated_download::require_named_regular_file;
pub(super) use authenticated_download::verify_named_download_bytes;
pub(super) use build_project_identity::BuildProjectIdentity;
#[cfg(windows)]
pub use check_development_forge_cache::check_named_forge_cache;
pub use development_build_report::DevelopmentBuildReport;
pub(super) use development_project::ensure_projection_client_plan;
pub(in crate::jar_build::engine) use development_project::ensure_projection_smoke_supported;
pub use development_project::invoke_development_project;
pub(super) use development_project::prepare_catalog_identity;
pub(in crate::jar_build::engine) use json_optional_branch_name::JsonOptionalBranchName;
pub(super) use named_compile::PROJECT_COMPILE_ANNOTATION_COORDINATES;
pub(crate) use named_compile::catalog_native_cache_path;
pub use named_compile::preflight_named_cache_root;
pub use named_compile::resolve_native_cache_path;
pub(super) use named_compile::select_project_compile_grammars;
pub(crate) use named_compile::select_source_cache_with_home;
pub(in crate::jar_build::engine) use named_compile::selected_named_cache_owner;
pub use named_compile_options::NamedCompileOptions;
pub(super) use named_compile_sdk::java_plan_from_resolution;
pub(super) use named_compile_sdk::named_sdk_identity;
pub(super) use named_compile_sdk::resolve_checked_java_home;
pub(in crate::jar_build::engine) use named_compile_sdk::verify_named_sdk_identity;
pub(super) use named_nfrt_compile::NEOFORM_RUNTIME_COORDINATE;
pub(super) use named_nfrt_compile::execute_named_neoform_compile;
pub(super) use named_nfrt_compile::resolve_catalog_minecraft_plan;
pub(super) use named_nfrt_compile::resolve_development_minecraft_plan;
pub(in crate::jar_build::engine) use named_nfrt_compile::with_named_neoform_compile_context;
pub(in crate::jar_build::engine) use named_nfrt_compile::with_named_neoform_context;
pub use named_pinned_sdk::NamedPinnedSdk;
pub use named_pinned_sdk::select_named_pinned_sdk;
pub(super) use native_planning_options::NativePlanningOptions;
pub use sdk_availability::SdkAvailability;
pub use selected_source_cache::SelectedSourceCache;
pub use selected_source_cache::select_branch_source_cache_with_home;
pub use selected_source_cache::select_project_source_cache;
pub use selected_source_cache::select_project_source_cache_with_home;
pub use selected_source_cache::select_source_cache;
