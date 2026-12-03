use super::CoreProjectCompileArgs;
use super::native_sdk_environment::NativeSdkEnvironment;
use super::native_sdk_selection::NativeSdkSelection;
use super::native_sdk_selection::select_native_sdk;
use eyre::Result;
use eyre::ensure;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::jar_build::engine::SdkAvailability;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::CacheHome;
use sfm_projection::catalog_owned_project::CatalogOwnedProject;
use sfm_projection::catalog_owned_project::collect_catalog_project_from_metadata;
use sfm_projection::catalog_project_metadata::CatalogProjectMetadata;
use sfm_projection::core_catalog::CoreCatalog;
use sfm_projection::projection_environment::ProjectionEnvironment;
use std::path::Path;

pub(super) fn admit_named_project(
    host: &MinecraftToolchainEnvironment,
    args: &CoreProjectCompileArgs,
    catalog: CoreCatalog,
    cache_home: Option<&CacheHome>,
    invocation_dir: &Path,
    cancellation: &CancellationToken,
) -> Result<(CatalogOwnedProject, NativeSdkSelection)> {
    let metadata = CatalogProjectMetadata::load(catalog)?;
    let collected =
        collect_catalog_project_from_metadata(&metadata, &args.project.projection, false)?;
    let compiler_major = collected.build_target().java_major;
    cancellation.bail_if_cancelled()?;
    let (checked, sdk) = match collected.environment() {
        ProjectionEnvironment::Release => {
            let checked = collected.admit_release_invocation()?;
            let sdk = select_native_sdk(
                NativeSdkEnvironment {
                    host,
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
                    host,
                    cache_home,
                    invocation_dir,
                },
                args,
                &metadata.catalog,
                compiler_major,
                SdkAvailability::InstallIfMissing,
                cancellation,
            )?;
            let checked = collected.prepare_development_invocation(false)?;
            ensure!(
                sdk.recheck(
                    args,
                    &metadata.catalog,
                    cache_home,
                    invocation_dir,
                    cancellation
                )?,
                "selected Java changed during development synchronization"
            );
            (checked, sdk)
        }
    };
    Ok((checked, sdk))
}
