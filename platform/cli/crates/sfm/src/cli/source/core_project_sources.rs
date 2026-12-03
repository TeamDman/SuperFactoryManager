//! Explicit released source view; not source-provider configuration/admission.
use super::CoreProjectCompileArgs;
use super::CoreProjectSelectionArgs;
use super::admit_named_project;
use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use figue as args;
use sfm_build::jar_build::NamedCompileOptions;
use sfm_build::jar_build::SourceOutputLayout;
use sfm_build::jar_build::engine::invoke_named_source_outputs;
use sfm_build::jar_build::engine::preflight_named_source_output_target;
use sfm_build::jar_build::engine::validate_named_source_output_project;
use sfm_core::cancellation::CancellationToken;
use sfm_projection::core_catalog::CoreCatalog;
use sfm_projection::projection_environment::ProjectionEnvironment;
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct CoreProjectSourcesArgs {
    #[facet(flatten)]
    pub project: CoreProjectSelectionArgs,
    /// Explicit SDK home; otherwise use the selected lock pin.
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
    /// Guarded native root; defaults to the configured SFM cache root.
    #[facet(default, args::named)]
    pub cache_root: Option<PathBuf>,
    /// Return the verified source archive or a persistent, verified filetree.
    #[facet(default, args::named)]
    pub layout: SourceOutputLayout,
}

pub(super) fn invoke(
    args: &CoreProjectSourcesArgs,
    cancellation: &CancellationToken,
    invocation_dir: &Path,
    homes: &InvocationHomes,
) -> Result<CliOutput> {
    cancellation.bail_if_cancelled()?;
    let initial = CoreCatalog::load(args.project.root()?, invocation_dir)?;
    let entry = initial.catalog.entry(&args.project.projection)?;
    ensure!(
        entry.environment == ProjectionEnvironment::Release,
        "source project sources requires a released projection"
    );
    preflight_named_source_output_target(entry.target_id()?, &entry.minecraft_version)?;
    // Reuse the compile route's SDK/root/current-source admission. There are no
    // source-root, extraction-destination, profile or build-output overrides.
    let compile = CoreProjectCompileArgs {
        project: CoreProjectSelectionArgs {
            repo_root: args.project.repo_root.clone(),
            projection: args.project.projection.clone(),
        },
        dependency_profile: None,
        java_home: args.java_home.clone(),
        cache_root: args.cache_root.clone(),
        isolated_project_cache: None,
        rebuild_shared_mcp: false,
        output_name: None,
        explain_rebuild: false,
        wait_for_build_lock: false,
    };
    let (checked, sdk) = admit_named_project(
        homes.host(),
        &compile,
        initial,
        homes.available_cache_home(),
        invocation_dir,
        cancellation,
    )?;
    validate_named_source_output_project(&checked)?;
    Ok(CliOutput::facet(invoke_named_source_outputs(
        checked,
        &NamedCompileOptions {
            cache_home: homes.available_cache_home().cloned(),
            host: homes.host().clone(),
            java_trust: homes.java_trust().clone(),
            java_home: sdk.home,
            cache_root: Some(sdk.cache_root),
            pinned_sdk: sdk.pinned,
            isolated_project_cache: None,
            rebuild_shared_mcp: false,
            explain_rebuild: false,
            wait_for_build_lock: false,
        },
        args.layout,
        cancellation,
    )?))
}

#[cfg(test)]
#[path = "core_project_sources_tests.rs"]
mod tests;
