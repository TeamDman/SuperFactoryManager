pub mod audit;
pub mod cache;
pub mod check_everything;
mod cli;
#[cfg(test)]
mod cli_to_args_tests;
pub mod client;
pub mod container;
pub mod control;
pub mod curseforge;
pub mod dependency;
pub mod dev;
pub mod game_test;
pub mod github;
pub mod global_args;
pub mod hash;
pub mod home;
use sfm_build::invocation_executable;
mod invocation_homes;
pub mod jar;
pub mod jdk;
mod legacy_release_admission;
#[cfg(test)]
mod legacy_release_admission_tests;
pub mod loader;
pub mod modrinth;
pub mod output;
pub mod project_catalog;
mod projection_selector;
pub mod puppet;
mod puppet_artifacts;
mod puppet_matrix;
pub mod record;
pub mod repo_root;
mod resolved_catalog_projection;
pub mod review;
pub mod run;
pub mod server;
pub mod source;
pub mod symbol;
pub mod syntax;
pub mod test;
mod test_preflight_args;
mod workspace_target_selection;

pub use cli::*;
pub use invocation_homes::InvocationHomes;

mod dependency_source_recommendation;
