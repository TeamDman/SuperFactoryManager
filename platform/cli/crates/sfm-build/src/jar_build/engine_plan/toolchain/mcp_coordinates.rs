use crate::jar_build::ArtifactId;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::McpConfigPlan;
use eyre::Result;

pub(in crate::jar_build::engine::engine_plan) fn add_mcp_tool_coordinates(
    coordinates: &mut Vec<(ArtifactId, MavenCoordinate, ArtifactPurpose)>,
    mcp_config: Option<&McpConfigPlan>,
) -> Result<()> {
    for (id, function_name, fallback_coordinate, required_for) in [
        (
            "tool-installer-tools-1-2",
            "mergeMappings",
            "net.minecraftforge:installertools:1.2.0:fatjar",
            "MCPConfig MERGE_MAPPING function",
        ),
        (
            "tool-installer-tools-1-3",
            "bundleExtractJar",
            "net.minecraftforge:installertools:1.3.0:fatjar",
            "MCPConfig server bundle extraction",
        ),
        (
            "tool-forgeflower",
            "decompile",
            "net.minecraftforge:forgeflower:1.5.605.9",
            "MCPConfig decompile function",
        ),
        (
            "tool-mergetool-1-1-5",
            "merge",
            "net.minecraftforge:mergetool:1.1.5:fatjar",
            "MCPConfig client/server merge function",
        ),
        (
            "tool-fart",
            "rename",
            "net.minecraftforge:ForgeAutoRenamingTool:0.1.22:all",
            "MCPConfig rename and jar remapping",
        ),
        (
            "tool-diffpatch",
            "patch",
            "net.minecraftforge:DiffPatch:2.0.12:all",
            "MCPConfig and Forge source patch application",
        ),
        (
            "tool-access-transformers",
            "accessTransformers",
            "net.minecraftforge:accesstransformers:8.0.4:fatjar",
            "Forge access transformer application",
        ),
        (
            "tool-specialsource",
            "reobfuscate",
            "net.md-5:SpecialSource:1.11.0:shaded",
            "Forge-style jar reobfuscation",
        ),
    ] {
        coordinates.push((
            ArtifactId::from(id),
            MavenCoordinate::parse(&mcp_function_coordinate(
                mcp_config,
                function_name,
                fallback_coordinate,
            ))?,
            ArtifactPurpose::from(required_for),
        ));
    }

    Ok(())
}

fn mcp_function_coordinate(
    mcp_config: Option<&McpConfigPlan>,
    function_name: &str,
    fallback_coordinate: &str,
) -> String {
    mcp_config
        .and_then(|config| config.function_coordinates.get(function_name))
        .cloned()
        .unwrap_or_else(|| fallback_coordinate.to_string())
}

pub(in crate::jar_build::engine) fn parchment_coordinate(
    mapping_version: &str,
) -> Result<MavenCoordinate> {
    let parts = mapping_version.split('-').collect::<Vec<_>>();
    let (mc_version, date) = match parts.as_slice() {
        [date, mc_version] if looks_like_parchment_date(date) => (*mc_version, *date),
        [mc_version, date] if looks_like_parchment_date(date) => (*mc_version, *date),
        [mc_version, date, _target_version] if looks_like_parchment_date(date) => {
            (*mc_version, *date)
        }
        _ => {
            eyre::bail!("Unsupported parchment mapping_version: {mapping_version}");
        }
    };
    MavenCoordinate::parse(&format!(
        "org.parchmentmc.data:parchment-{mc_version}:{date}@zip"
    ))
}

fn looks_like_parchment_date(value: &str) -> bool {
    let mut parts = value.split('.');
    let Some(year) = parts.next() else {
        return false;
    };
    year.len() == 4
        && year.chars().all(|character| character.is_ascii_digit())
        && parts.all(|part| {
            !part.is_empty() && part.chars().all(|character| character.is_ascii_digit())
        })
}
