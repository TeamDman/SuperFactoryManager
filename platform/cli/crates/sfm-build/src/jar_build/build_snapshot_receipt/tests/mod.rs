mod fixtures;
mod materialization_tests;
#[cfg(windows)]
mod owned_paths_tests;
mod publication_tests;
mod reuse_tests;
mod validation_tests;

pub(super) use fixtures::java;
pub(super) use fixtures::project;
