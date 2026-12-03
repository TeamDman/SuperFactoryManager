//! Artifact resolution with an opt-in exact released-input boundary.
//!
//! Legacy constructors retain existing behavior. Named native planner and
//! external-tool integration remain separate gates, not implied by this API.

mod explicit_artifact_source;
mod local_cached_artifact;
mod maven_cache_path;
mod resolver;

#[cfg(test)]
mod immutable_catalog_tests;
#[cfg(test)]
mod producer_native_tests;

pub(super) use maven_cache_path::maven_cache_path_for;
pub(super) use resolver::Resolver;
