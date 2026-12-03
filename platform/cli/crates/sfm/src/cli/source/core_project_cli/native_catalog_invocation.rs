use super::CoreProjectCompileArgs;
use super::native_sdk_environment::NativeSdkEnvironment;
use super::native_sdk_selection::select_native_sdk;
use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
use eyre::Result;
use eyre::ensure;
use sfm_build::jar_build::engine::SdkAvailability;
#[cfg(windows)]
use sfm_build::jar_build::engine::check_named_forge_cache;
use sfm_build::jar_build::engine::preflight_named_jar_output_name;
use sfm_build::jar_build::invoke_development_project;
use sfm_core::cancellation::CancellationToken;
use sfm_projection::catalog_owned_project::CollectedCatalogProject;
use sfm_projection::catalog_owned_project::collect_catalog_project_from_metadata;
use sfm_projection::catalog_project_metadata::CatalogProjectMetadata;
use sfm_projection::core_catalog::CoreCatalog;
use sfm_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;
use sfm_projection::native_project_target::development_native_loader;
use sfm_projection::projection_environment::ProjectionEnvironment;
use std::path::Path;

pub(super) fn invoke_native_compile(
    args: &CoreProjectCompileArgs,
    cancellation: &CancellationToken,
    invocation_dir: &Path,
    homes: &InvocationHomes,
) -> Result<CliOutput> {
    ensure!(
        args.output_name.is_none(),
        "--output-name is only supported by source project jar"
    );
    invoke_native_catalog(args, false, cancellation, invocation_dir, homes)
}

pub(super) fn invoke_native_jar(
    args: &CoreProjectCompileArgs,
    cancellation: &CancellationToken,
    invocation_dir: &Path,
    homes: &InvocationHomes,
) -> Result<CliOutput> {
    ensure!(
        args.isolated_project_cache.is_none() && !args.rebuild_shared_mcp,
        "--isolated-project-cache and --rebuild-shared-mcp are compile-only"
    );
    preflight_named_jar_output_name(args.output_name.as_deref())?;
    invoke_native_catalog(args, true, cancellation, invocation_dir, homes)
}

pub(super) fn invoke_native_catalog(
    args: &CoreProjectCompileArgs,
    package: bool,
    cancellation: &CancellationToken,
    invocation_dir: &Path,
    homes: &InvocationHomes,
) -> Result<CliOutput> {
    cancellation.bail_if_cancelled()?;
    let (metadata, collected) = collect_native_catalog(args, package, invocation_dir)?;
    collected.native_profile()?;
    let compiler_major = collected.build_target().java_major;
    let cache_home = homes.available_cache_home();
    let (checked, sdk) = match collected.environment() {
        ProjectionEnvironment::Release => {
            ensure!(
                args.isolated_project_cache.is_none() && !args.rebuild_shared_mcp,
                "--isolated-project-cache and --rebuild-shared-mcp require a development projection"
            );
            let checked = collected.admit_release_invocation()?;
            let sdk = select_native_sdk(
                NativeSdkEnvironment {
                    host: homes.host(),
                    cache_home,
                    invocation_dir,
                },
                args,
                &metadata.catalog,
                compiler_major,
                SdkAvailability::InstallIfMissing,
                cancellation,
            )?;
            (checked, sdk)
        }
        ProjectionEnvironment::Dev => {
            let sdk = select_native_sdk(
                NativeSdkEnvironment {
                    host: homes.host(),
                    cache_home,
                    invocation_dir,
                },
                args,
                &metadata.catalog,
                compiler_major,
                SdkAvailability::InstallIfMissing,
                cancellation,
            )?;
            cancellation.bail_if_cancelled()?;
            let checked = collected.prepare_development_invocation(false)?;
            ensure!(
                sdk.recheck(
                    args,
                    &metadata.catalog,
                    cache_home,
                    invocation_dir,
                    cancellation
                )?,
                "selected Java changed after generation; retry with the current lock"
            );
            (checked, sdk)
        }
    };
    let options = sdk.compile_options(homes, args);
    Ok(CliOutput::facet(invoke_development_project(
        checked,
        NATIVE_DEPENDENCY_PROFILE,
        &options,
        package,
        args.output_name.as_deref(),
        cancellation,
    )?))
}

#[cfg(windows)]
pub(crate) fn check_development_forge_cache(
    args: &CoreProjectCompileArgs,
    cancellation: &CancellationToken,
    invocation_dir: &Path,
    homes: &InvocationHomes,
) -> Result<usize> {
    let (metadata, collected) = collect_native_catalog(args, false, invocation_dir)?;
    ensure!(
        collected.environment() == ProjectionEnvironment::Dev,
        "development native admission requires a development projection"
    );
    let checked = collected.check_current_development_invocation()?;
    let profile = checked.native_profile()?;
    let sdk = select_native_sdk(
        NativeSdkEnvironment {
            host: homes.host(),
            cache_home: homes.available_cache_home(),
            invocation_dir,
        },
        args,
        &metadata.catalog,
        checked.receipt().java_major,
        SdkAvailability::ExistingOnly(profile.pins.as_deref()),
        cancellation,
    )?;
    let options = sdk.compile_options(homes, args);
    check_named_forge_cache(
        &checked,
        &options,
        &profile.lock,
        profile.pins.as_deref(),
        cancellation,
    )
}

fn collect_native_catalog(
    args: &CoreProjectCompileArgs,
    package: bool,
    invocation_dir: &Path,
) -> Result<(CatalogProjectMetadata, CollectedCatalogProject)> {
    let profile = args
        .dependency_profile
        .as_deref()
        .unwrap_or(NATIVE_DEPENDENCY_PROFILE);
    ensure!(
        profile == NATIVE_DEPENDENCY_PROFILE,
        "native build requires the declared rust-toolchain profile"
    );
    if let Some(label) = args.isolated_project_cache.as_deref() {
        ensure!(
            !package
                && !label.is_empty()
                && label.len() <= 64
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')),
            "--isolated-project-cache requires a compile and a 1-64 character ASCII label"
        );
    }
    ensure!(
        !args.rebuild_shared_mcp || (!package && args.isolated_project_cache.is_some()),
        "--rebuild-shared-mcp requires a development compile with --isolated-project-cache"
    );
    let initial = CoreCatalog::load(args.project.root()?, invocation_dir)?;
    let entry = initial.catalog.entry(&args.project.projection)?;
    ensure!(
        !args.rebuild_shared_mcp
            || (entry.target_id()? == "1.19.2" && entry.minecraft_version == "1.19.2"),
        "--rebuild-shared-mcp supports only the dev 1.19.2 Forge projection"
    );
    development_native_loader(entry.target_id()?, &entry.minecraft_version)?;
    let metadata = CatalogProjectMetadata::load(initial)?;
    let collected =
        collect_catalog_project_from_metadata(&metadata, &args.project.projection, false)?;
    Ok((metadata, collected))
}
