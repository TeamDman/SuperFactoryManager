use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::LoaderToolchainPlan;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::engine_plan::dependencies::ParsedDependency;
use eyre::Result;

pub(in crate::jar_build::engine) fn resolve_loader_toolchain(
    dependencies: &[ParsedDependency],
    minecraft_version: &str,
    loader_version: &str,
) -> Result<LoaderToolchainPlan> {
    if let Some(dependency) = dependencies
        .iter()
        .find(|dependency| dependency.configuration == "minecraft")
    {
        let coordinate = dependency.coordinate.clone();
        let kind = if coordinate.group == "net.minecraftforge" && coordinate.artifact == "forge" {
            LoaderToolchainKind::ForgeGradleForge
        } else if coordinate.group == "net.neoforged" && coordinate.artifact == "forge" {
            LoaderToolchainKind::ForgeGradleNeoForgeGroup
        } else if coordinate.group == "net.neoforged" && coordinate.artifact == "neoforge" {
            LoaderToolchainKind::NeoGradleUserdev
        } else {
            eyre::bail!(
                "Unsupported ForgeGradle minecraft dependency: {}",
                coordinate
            );
        };

        return Ok(loader_toolchain_plan(kind, &coordinate));
    }

    if let Some(dependency) = dependencies.iter().find(|dependency| {
        dependency.coordinate.group == "net.neoforged"
            && dependency.coordinate.artifact == "neoforge"
    }) {
        return Ok(loader_toolchain_plan(
            LoaderToolchainKind::NeoGradleUserdev,
            &dependency.coordinate,
        ));
    }

    let fallback = MavenCoordinate::parse(&format!(
        "net.minecraftforge:forge:{minecraft_version}-{loader_version}"
    ))?;
    Ok(loader_toolchain_plan(
        LoaderToolchainKind::ForgeGradleForge,
        &fallback,
    ))
}

fn loader_toolchain_plan(
    kind: LoaderToolchainKind,
    base_coordinate: &MavenCoordinate,
) -> LoaderToolchainPlan {
    let userdev_coordinate = base_coordinate.with_classifier("userdev");
    let sources_coordinate = base_coordinate.with_classifier("sources");
    let universal_coordinate = base_coordinate.with_classifier("universal");

    LoaderToolchainPlan {
        kind,
        base_coordinate: base_coordinate.to_string(),
        userdev_coordinate: userdev_coordinate.to_string(),
        sources_coordinate: Some(sources_coordinate.to_string()),
        universal_coordinate: Some(universal_coordinate.to_string()),
    }
}
