//! Explicit released source view; not source-provider configuration/admission.
use super::CoreProjectCompileArgs;
use super::CoreProjectSelectionArgs;
use super::admit_named_project;
use crate::cancellation::CancellationToken;
use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
use crate::jar_build::NamedCompileOptions;
use crate::jar_build::SourceOutputLayout;
use crate::jar_build::engine::invoke_named_source_outputs;
use crate::jar_build::engine::preflight_named_source_output_recipe;
use crate::jar_build::engine::validate_named_source_output_project;
use crate::jar_build::prepare_named_frozen_recipe_project;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use figue as args;
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct CoreProjectSourcesArgs {
    #[facet(flatten)]
    pub project: CoreProjectSelectionArgs,
    /// Exact reviewed released `NeoForm` or MCP/Forge recipe; never a development profile.
    #[facet(args::named)]
    pub released_recipe: String,
    /// Explicit SDK home; otherwise use the selected lock pin.
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
    /// Guarded native root; defaults to this checkout's sfm-toolchain-data.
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
    preflight_named_source_output_recipe(
        entry.target_id()?,
        &entry.minecraft_version,
        &args.released_recipe,
    )?;
    // Reuse the compile route's SDK/root/current-source admission. There are no
    // source-root, extraction-destination, profile or build-output overrides.
    let compile = CoreProjectCompileArgs {
        project: CoreProjectSelectionArgs {
            repo_root: args.project.repo_root.clone(),
            projection: args.project.projection.clone(),
        },
        released_recipe: Some(args.released_recipe.clone()),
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
        invocation_dir,
        cancellation,
    )?;
    let frozen = prepare_named_frozen_recipe_project(
        checked,
        &args.released_recipe,
        homes.available_cache_home(),
    )?;
    validate_named_source_output_project(&frozen)?;
    Ok(CliOutput::facet(invoke_named_source_outputs(
        frozen,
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
