use super::parsed_dependency::ParsedDependency;
use super::tool_coordinates::add_project_tool_coordinates;
use crate::jar_build::ArtifactId;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::engine::ForgeUserdevPlan;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::LoaderToolchainPlan;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::McpConfigPlan;
use crate::jar_build::engine::NEOFORM_RUNTIME_COORDINATE;
use crate::jar_build::engine::engine_plan::toolchain::add_mcp_tool_coordinates;
use crate::jar_build::engine::engine_plan::toolchain::parchment_coordinate;
use eyre::Result;

pub(in crate::jar_build::engine) fn core_coordinates(
    loader_toolchain: &LoaderToolchainPlan,
    mapping_channel: &str,
    mapping_version: &str,
    userdev: &ForgeUserdevPlan,
    mcp_config: Option<&McpConfigPlan>,
    dependencies: &[ParsedDependency],
) -> Result<Vec<(ArtifactId, MavenCoordinate, ArtifactPurpose)>> {
    let mut coordinates = Vec::new();

    if let Some(sources) = userdev
        .sources
        .as_deref()
        .or(loader_toolchain.sources_coordinate.as_deref())
    {
        let artifact_id = if loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
            "neoforge-sources"
        } else {
            "forge-sources"
        };
        coordinates.push((
            ArtifactId::from(artifact_id),
            MavenCoordinate::parse(sources)?,
            ArtifactPurpose::from("Loader source patch application"),
        ));
    }

    if let Some(universal) = userdev
        .universal
        .as_deref()
        .or(loader_toolchain.universal_coordinate.as_deref())
    {
        let artifact_id = if loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
            "neoforge-universal"
        } else {
            "forge-universal"
        };
        coordinates.push((
            ArtifactId::from(artifact_id),
            MavenCoordinate::parse(universal)?,
            ArtifactPurpose::from("Loader userdev resource merge"),
        ));
    }

    let neoform_coordinate = userdev.neo_form.as_ref().or_else(|| {
        (loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev)
            .then_some(userdev.mcp.as_ref())
            .flatten()
    });
    if let Some(neo_form) = neoform_coordinate {
        coordinates.push((
            ArtifactId::from("neoform-config"),
            MavenCoordinate::parse(neo_form)?,
            ArtifactPurpose::from("NeoForm clean-slate Minecraft pipeline"),
        ));
    }

    if mapping_channel == "parchment" {
        coordinates.push((
            ArtifactId::from("parchment-data"),
            parchment_coordinate(mapping_version)?,
            ArtifactPurpose::from("Parchment names layered over official mappings"),
        ));
    }

    add_userdev_library_coordinates(&mut coordinates, userdev)?;

    if loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        coordinates.push((
            ArtifactId::from("tool-neoform-runtime"),
            MavenCoordinate::parse(NEOFORM_RUNTIME_COORDINATE)?,
            ArtifactPurpose::from("NeoForm Runtime userdev execution"),
        ));
        add_userdev_test_library_coordinates(&mut coordinates, userdev)?;
        add_project_tool_coordinates(&mut coordinates, dependencies)?;
        return Ok(coordinates);
    }

    if let Some(binpatcher) = &userdev.binpatcher {
        coordinates.push((
            ArtifactId::from("forge-binarypatcher"),
            MavenCoordinate::parse(binpatcher)?,
            ArtifactPurpose::from("Forge binary patch application"),
        ));
    }

    add_mcp_tool_coordinates(&mut coordinates, mcp_config)?;

    add_project_tool_coordinates(&mut coordinates, dependencies)?;

    Ok(coordinates)
}

fn add_userdev_library_coordinates(
    coordinates: &mut Vec<(ArtifactId, MavenCoordinate, ArtifactPurpose)>,
    userdev: &ForgeUserdevPlan,
) -> Result<()> {
    let mut userdev_coordinates = userdev
        .libraries
        .iter()
        .chain(userdev.modules.iter())
        .cloned()
        .collect::<Vec<_>>();
    userdev_coordinates.sort();
    userdev_coordinates.dedup();

    for (index, coordinate) in userdev_coordinates.iter().enumerate() {
        coordinates.push((
            ArtifactId::from(format!("forge-userdev-library-{index}")),
            MavenCoordinate::parse(coordinate)?,
            ArtifactPurpose::from("Forge userdev compile classpath"),
        ));
    }
    Ok(())
}

fn add_userdev_test_library_coordinates(
    coordinates: &mut Vec<(ArtifactId, MavenCoordinate, ArtifactPurpose)>,
    userdev: &ForgeUserdevPlan,
) -> Result<()> {
    for (index, coordinate) in userdev.test_libraries.iter().enumerate() {
        coordinates.push((
            ArtifactId::from(format!("forge-userdev-test-library-{index}")),
            MavenCoordinate::parse(coordinate)?,
            ArtifactPurpose::from("Forge userdev game-test runtime classpath"),
        ));
    }
    Ok(())
}
