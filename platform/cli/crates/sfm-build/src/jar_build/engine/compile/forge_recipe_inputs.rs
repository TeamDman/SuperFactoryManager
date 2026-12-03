use crate::jar_build::engine::ArtifactId;
use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::ArtifactPurpose;
use crate::jar_build::engine::ArtifactSource;
use crate::jar_build::engine::CatalogOwnedProject;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::artifact_provenance;
use crate::jar_build::engine::core_coordinates;
use crate::jar_build::engine::native_packaging_properties;
use crate::jar_build::engine::project_v3_dependencies;
use crate::jar_build::engine::read_forge_userdev;
use crate::jar_build::engine::read_mcp_config;
use crate::jar_build::engine::required_property;
use crate::jar_build::engine::resolve_loader_toolchain;
use crate::jar_build::engine::resolve_locked_artifact_path;
use crate::jar_build::engine::resolve_mapping_settings;
use crate::jar_build::engine::should_plan_project_dependency;
use crate::jar_build::forge_cache_recipe::FORGE_ARTIFACTS;
use crate::jar_build::forge_cache_recipe::ForgeCacheRecipePlan;
use crate::jar_build::forge_cache_recipe::MCP_ARTIFACTS;
use crate::jar_build::forge_cache_recipe::RecipeArtifact;
use crate::jar_build::forge_cache_recipe::RecipeJava;
use crate::jar_build::forge_cache_recipe::RecipeLoader;
use crate::jar_build::forge_cache_recipe::RecipeMinecraft;
use crate::toolchain_lockfile_schema::version::v3::ArtifactLockfileV3;
use crate::toolchain_lockfile_schema::version::v3::ArtifactProvenanceV3;
use crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
use crate::toolchain_lockfile_schema::version::v3::ArtifactV3;
use crate::toolchain_lockfile_schema::version::v3::ComponentAcquisitionV3;
use crate::toolchain_lockfile_schema::version::v3::ToolchainComponentKindV3;
use eyre::OptionExt as _;
use eyre::Result;
use eyre::ensure;
use sfm_core::hash::ContentHash;
use std::collections::BTreeMap;
use std::path::Path;

pub(in crate::jar_build::engine) fn locked_forge_recipe(
    project: &CatalogOwnedProject,
    lock: &ArtifactLockfileV3,
    java: RecipeJava,
    common_cache: &Path,
) -> Result<(ForgeCacheRecipePlan, BTreeMap<String, ContentHash>)> {
    let properties =
        native_packaging_properties(project.selected_input("gradle.properties")?.output_bytes())?;
    let version = required_property(&properties, "minecraft_version")?;
    ensure!(
        version == project.identity().minecraft_version && version == "1.19.2",
        "Forge recipe requires the current Minecraft 1.19.2 projection"
    );
    let dependencies = project_v3_dependencies(lock)?;
    let loader = resolve_loader_toolchain(
        &dependencies,
        version,
        required_property(&properties, "neo_version")?,
    )?;
    ensure!(
        loader.kind == LoaderToolchainKind::ForgeGradleForge,
        "Forge recipe requires ForgeGradle"
    );
    let (mapping_channel, mapping_version) = resolve_mapping_settings(&properties, version);

    let mut by_coordinate = BTreeMap::<&str, Vec<&ArtifactV3>>::new();
    for pin in &lock.artifacts {
        if let Some(coordinate) = pin.coordinate.as_deref() {
            by_coordinate.entry(coordinate).or_default().push(pin);
        }
    }
    let selected = |coordinate: &str| -> Result<&ArtifactV3> {
        let Some([pin]) = by_coordinate.get(coordinate).map(Vec::as_slice) else {
            eyre::bail!("Expected a unique Forge recipe pin for {coordinate}");
        };
        Ok(*pin)
    };
    let userdev_pin = selected(&loader.userdev_coordinate)?;
    let userdev = read_forge_userdev(&metadata_artifact(
        "forge-userdev",
        userdev_pin,
        project,
        common_cache,
    )?)?;
    let mcp_pin = selected(
        userdev
            .mcp
            .as_deref()
            .ok_or_eyre("Missing MCP coordinate in Forge userdev")?,
    )?;
    let mcp = read_mcp_config(&metadata_artifact(
        "mcp-config",
        mcp_pin,
        project,
        common_cache,
    )?)?;
    let mut artifacts = vec![
        recipe_pin("forge-userdev", userdev_pin),
        recipe_pin("mcp-config", mcp_pin),
    ];
    for (role, coordinate, _) in core_coordinates(
        &loader,
        &mapping_channel,
        &mapping_version,
        &userdev,
        Some(&mcp),
        &dependencies,
    )? {
        let id = role.0.as_str();
        if MCP_ARTIFACTS.contains(&id)
            || FORGE_ARTIFACTS.contains(&id)
            || matches!(id, "parchment-data" | "tool-specialsource")
        {
            artifacts.push(recipe_pin(id, selected(&coordinate.to_string())?));
        }
    }
    let mut remaps = BTreeMap::new();
    for dependency in &dependencies {
        if dependency.artifact_treatment == ArtifactTreatmentV3::LoaderManagedMod
            && should_plan_project_dependency(&loader, dependency)
        {
            let coordinate = dependency.coordinate.to_string();
            let pin = selected(&coordinate)?;
            remaps.insert(coordinate, pin.hash);
        }
    }
    Ok((
        ForgeCacheRecipePlan {
            minecraft_version: version.to_owned(),
            java,
            loader_toolchain: RecipeLoader {
                base_coordinate: loader.base_coordinate,
            },
            minecraft: RecipeMinecraft {
                version_json: recipe_pin(
                    "minecraft-version-json",
                    minecraft_version_pin(lock, version)?,
                ),
            },
            artifacts,
        },
        remaps,
    ))
}

fn recipe_pin(role: &str, pin: &ArtifactV3) -> RecipeArtifact {
    RecipeArtifact {
        id: role.to_owned(),
        coordinate: pin.coordinate.clone(),
        content_hash: Some(pin.hash.to_string()),
    }
}

fn metadata_artifact(
    role: &str,
    pin: &ArtifactV3,
    project: &CatalogOwnedProject,
    common_cache: &Path,
) -> Result<ArtifactPlan> {
    ensure!(
        pin.provenance == ArtifactProvenanceV3::RemoteMaven,
        "Expected a locked Maven archive for {role}"
    );
    let provenance = artifact_provenance(
        ArtifactSource::RemoteMaven,
        pin.coordinate.clone(),
        pin.repository_id.clone(),
        pin.url.clone(),
        None,
        None,
        pin.hash,
    );
    Ok(ArtifactPlan {
        id: ArtifactId::from(role),
        coordinate: pin.coordinate.clone(),
        repository: pin.repository_id.clone(),
        url: pin.url.clone(),
        cache_path: resolve_locked_artifact_path(
            &pin.cache_path,
            project.project_root(),
            common_cache,
        ),
        content_hash: Some(pin.hash),
        downloaded: false,
        required_for: ArtifactPurpose::from("Forge recipe metadata"),
        provenance,
    })
}

fn minecraft_version_pin<'a>(
    lock: &'a ArtifactLockfileV3,
    version: &str,
) -> Result<&'a ArtifactV3> {
    let dependency = lock
        .dependencies
        .iter()
        .find(|d| d.id == lock.platform.minecraft_dependency)
        .ok_or_eyre("Missing selected Minecraft dependency")?;
    let mut matches = dependency.components.iter().filter(|component| matches!(
        &component.declaration.acquisition,
        ComponentAcquisitionV3::Toolchain(toolchain) if toolchain.kind == ToolchainComponentKindV3::Minecraft && toolchain.requested_version == version
    ));
    let component = matches
        .next()
        .ok_or_eyre("Missing Minecraft component for the selected version")?;
    ensure!(
        matches.next().is_none(),
        "Ambiguous Minecraft component for {version}"
    );
    let checks = &component.derived_checks;
    let pin = lock
        .artifacts
        .iter()
        .find(|pin| pin.id == checks.artifact_id)
        .ok_or_eyre("Missing Minecraft version JSON pin")?;
    ensure!(
        pin.owner.as_ref().is_some_and(
            |owner| owner.dependency_id == dependency.id && owner.component_id == component.id
        ) && pin.coordinate.is_none()
            && pin.hash == checks.expected_hash
            && pin.cache_path == checks.cache_path
            && pin.provenance == ArtifactProvenanceV3::RemoteHttp
            && pin
                .url
                .as_deref()
                .is_some_and(|url| url.ends_with(&format!("/{version}.json"))),
        "Minecraft version JSON pin does not match the selected component"
    );
    Ok(pin)
}
