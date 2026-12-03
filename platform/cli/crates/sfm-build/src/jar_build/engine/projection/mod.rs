mod compiled_projection;
mod java_imports;
mod named_sdk_launch;
mod named_sdk_launch_spelling;
mod named_sdk_spelling_input;
mod prepared_projection;
mod projection_operation;
mod source_catalog;
mod source_outputs;
mod static_java_catalog_entry;

pub use compiled_projection::CompiledProjection;
pub(super) use named_sdk_launch::refuse_named_sdk_jvm_overrides;
pub(in crate::jar_build::engine) use named_sdk_launch::resolve_named_java_with_verified_spelling;
pub(super) use named_sdk_launch_spelling::NamedSdkLaunchSpelling;
pub use prepared_projection::PreparedProjection;
pub use projection_operation::ProjectionOperation;
#[cfg(test)]
pub(in crate::jar_build::engine) use projection_operation::checked_projection_identity;
#[cfg(test)]
pub(super) use projection_operation::execute_prepared_projection_operation;
pub(in crate::jar_build::engine) use projection_operation::invoke_projection_operation;
pub(in crate::jar_build::engine) use projection_operation::neoform_source_filetree_path;
pub(crate) use source_catalog::invoke_project_source_catalog;
pub(crate) use source_catalog::invoke_source_catalog;
pub(in crate::jar_build::engine) use source_catalog::validate_static_puppet_selection_for_target;
pub(in crate::jar_build::engine) use source_outputs::execute_source_output_target;
pub(crate) use source_outputs::invoke_catalog_platform_source_output;
pub(crate) use source_outputs::invoke_source_outputs;
