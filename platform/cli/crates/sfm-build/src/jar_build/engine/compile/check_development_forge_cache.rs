use super::forge_recipe_inputs::locked_forge_recipe;
use super::named_compile_options::NamedCompileOptions;
use super::named_compile_sdk::forge_check_recipe_java;
use crate::cancellation::CancellationToken;
use crate::jar_build::engine::dependency_remap_cache;
use crate::jar_build::engine::forge_preparation_cache;
use crate::jar_build::engine::jar::SPECIALSOURCE_REVIEWED_COORDINATE;
use crate::source_projection::catalog_owned_project::CatalogOwnedProject;
use crate::toolchain_lockfile_schema::version::v3::ArtifactLockfileV3;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;

#[tracing::instrument(target = "sfm_build::jar_build::engine", level = "info", skip_all, fields(projection = %project.receipt().projection_key))]
/// # Errors
/// Returns an error if the selected Forge cache or its locked inputs cannot be checked.
pub fn check_named_forge_cache(
    project: &CatalogOwnedProject,
    options: &NamedCompileOptions,
    lock: &ArtifactLockfileV3,
    pins: Option<&[JdkPinV4]>,
    cancellation: &CancellationToken,
) -> eyre::Result<usize> {
    use crate::jar_build::forge_cache_recipe::forge_slot;
    use crate::jar_build::forge_cache_recipe::remap_fingerprint;
    use crate::source_projection::projection_environment::ProjectionEnvironment;

    cancellation.bail_if_cancelled()?;
    let receipt = project.receipt();
    eyre::ensure!(
        receipt.environment == ProjectionEnvironment::Dev
            && receipt.target_id == "1.19.2"
            && receipt.minecraft_version == "1.19.2",
        "Forge cache checks require a development Minecraft 1.19.2 projection"
    );
    eyre::ensure!(
        forge_preparation_cache::clean_environment(&options.host),
        "Inherited JVM settings prevent shared Forge preparation reuse"
    );
    let root = options
        .cache_root
        .as_deref()
        .ok_or_else(|| eyre::eyre!("Forge cache check requires the selected cache root"))?;
    let (root, _root_hold) = forge_preparation_cache::hold_existing_directory(root)?
        .ok_or_else(|| eyre::eyre!("Missing selected Forge cache root {}", root.display()))?;
    let common_cache = root.join("minecraft-toolchain");
    let java = forge_check_recipe_java(options, project, pins, &common_cache, cancellation)?;
    let (recipe, remaps) = locked_forge_recipe(project, lock, java, &common_cache)?;
    let tool = recipe
        .artifacts
        .iter()
        .find(|a| a.id == "tool-specialsource");
    eyre::ensure!(
        tool.is_some_and(
            |a| a.coordinate.as_deref() == Some(SPECIALSOURCE_REVIEWED_COORDINATE)
                && a.content_hash
                    .as_deref()
                    .is_some_and(|pin| ContentHash::parse(pin).is_ok())
        ),
        "Unreviewed SpecialSource remapping tool"
    );
    let at = project.selected_input(forge_preparation_cache::AT_OUTPUT)?;
    let check = || cancellation.bail_if_cancelled();
    let hold = |kind, at, roles: &[&'static str]| {
        let fingerprint = recipe.fingerprint(kind, at)?;
        let key = forge_slot(
            &recipe.minecraft_version,
            &recipe.loader_toolchain.base_coordinate,
        );
        let store = root.join("forge-preparation-v1").join(kind);
        forge_preparation_cache::adopt_legacy_directory(&store, &key, &fingerprint, cancellation)?;
        let path = store.join(key);
        let (path, _ancestry) = forge_preparation_cache::hold_existing_directory(&path)?
            .ok_or_else(|| eyre::eyre!("{kind} preparation cache miss at {}", path.display()))?;
        forge_preparation_cache::hold_shared_preparation(&path, &fingerprint, kind, roles, &check)?
            .ok_or_else(|| eyre::eyre!("Incomplete {kind} preparation at {}", path.display()))
    };
    let _mcp = hold(
        "mcp",
        None,
        &["patched_sources.jar", "merged_mappings.tsrg", "renamed.jar"],
    )?;
    let forge = hold(
        "forge",
        Some(at.output_bytes()),
        &[
            "official_sources.jar",
            "deobfuscated_sources.jar",
            "srg_to_official.tsrg",
            "official_to_srg.tsrg",
            "dev_compile.jar",
        ],
    )?;
    let mapping = forge
        .path("forge", "srg_to_official.tsrg")
        .ok_or_else(|| eyre::eyre!("Missing held Forge mapping"))?;
    let shared_key = recipe.remap_recipe(&ContentHash::from_path(
        mapping,
        ContentHashAlgorithm::Blake3,
    )?)?;
    for (coordinate, pin) in &remaps {
        check()?;
        let fingerprint = remap_fingerprint(&shared_key, coordinate, &pin.to_string());
        dependency_remap_cache::hold_published_remap(
            &root,
            &forge_slot(&recipe.minecraft_version, coordinate),
            &fingerprint,
            cancellation,
        )?
        .ok_or_else(|| eyre::eyre!("Forge dependency remap cache miss for {coordinate}"))?;
    }
    check()?;
    Ok(remaps.len())
}
