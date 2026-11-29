use sfm_core::artifact_lock;
use sfm_core::branch_targets;
use sfm_core::cancellation;
use sfm_core::colour;
use sfm_core::duration_watchdog;
use sfm_core::file_identity;
#[cfg(test)]
use sfm_core::git_fixture;
use sfm_core::git_read;
#[cfg(any(test, feature = "test-fixtures"))]
use sfm_core::gradle_dot_properties_file_content;
#[cfg(any(test, feature = "test-fixtures"))]
use sfm_core::mod_version;
use sfm_core::one_password;
use sfm_core::paths;
use sfm_core::payload_fetcher;
use sfm_core::sfm_gradle_dot_properties_file_content;
use sfm_core::sfm_mod_name;
use sfm_core::terminal_output;
use sfm_core::worktree;
use sfm_lockfile::toolchain_lockfile_schema;
pub mod branch_selector;
pub mod curseforge;
pub mod dependency_classfile_stubs;
pub mod dependency_inventory;
pub mod dependency_locked_sources;
pub mod dependency_sources;
pub mod invocation_executable;
pub mod jar_build;
pub mod java_source_catalog;
pub mod jdk;
pub mod jdk_artifact_cache;
pub mod jdk_install_control;
pub mod modrinth;
pub mod popular_minecraft_versions;
pub mod prism;
pub mod source_archive;
pub mod source_cache;
pub mod source_decompile;
pub mod source_git;
pub mod source_maven;
pub mod source_projection;
pub mod source_provider;
pub const GIT_REVISION: &str = env!("GIT_REVISION");

// Preserve the locked gix pack feature set for workspace tests.
#[cfg(test)]
use gix_pack as _;
