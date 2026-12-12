mod incremental_javac;
mod incremental_javac_manifest;
mod incremental_javac_outcome;
mod incremental_source_entry;
mod java_compilation_cache;
mod neogradle_constructor_debug_names;
mod optional_java_source_set;
mod optional_resource_source_set;
mod project_compile;
#[cfg(test)]
pub(in crate::jar_build::engine) use java_compilation_cache::main_compilation_cache_matches;
#[cfg(test)]
pub(in crate::jar_build::engine) use java_compilation_cache::project_java_cache_reuse_allowed;
#[cfg(test)]
pub(in crate::jar_build::engine) use java_compilation_cache::required_main_class_output;
pub(in crate::jar_build::engine) use java_compilation_cache::verified_java_cache_matches;
pub(in crate::jar_build::engine) use java_compilation_cache::write_project_java_cache;
pub(in crate::jar_build::engine) use optional_java_source_set::compile_optional_java_source_set;
pub(in crate::jar_build::engine) use optional_resource_source_set::stage_optional_resource_source_set;
pub(in crate::jar_build::engine) use project_compile::execute_project_compile;
pub(in crate::jar_build::engine) use project_compile::requires_forge_dependency_deobf;
