mod core_coordinates;
#[cfg(any(windows, target_os = "linux"))]
mod nfrt_dependency_rows;
mod parsed_dependency;
mod project_artifact_lockfile;
mod projected_dependencies;
mod runtime_dependencies;
mod tool_coordinates;

pub(in crate::jar_build::engine) use core_coordinates::core_coordinates;
#[cfg(any(windows, target_os = "linux"))]
pub(in crate::jar_build) use nfrt_dependency_rows::development_nfrt_dependency_rows;
pub(in crate::jar_build::engine) use parsed_dependency::ParsedDependency;
pub(in crate::jar_build::engine) use project_artifact_lockfile::project_v3_artifact_lockfile;
pub(in crate::jar_build::engine) use projected_dependencies::project_v3_dependencies;
pub(in crate::jar_build::engine) use projected_dependencies::read_projected_dependencies;
pub(in crate::jar_build::engine) use runtime_dependencies::add_transitive_runtime_dependency_plans;
pub(in crate::jar_build::engine) use runtime_dependencies::should_plan_project_dependency;
#[cfg(test)]
pub(in crate::jar_build::engine) use tool_coordinates::add_project_tool_coordinates;
pub(in crate::jar_build::engine) use tool_coordinates::antlr_tool_version;
