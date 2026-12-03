use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::McpConfigJson;
use crate::jar_build::engine::McpConfigPlan;
use crate::jar_build::engine::McpPatchData;
use crate::jar_build::engine::engine_mappings_compare_artifacts::read_zip_json_entry;
use eyre::Result;

pub(in crate::jar_build::engine) fn read_mcp_config(
    artifact: &ArtifactPlan,
) -> Result<McpConfigPlan> {
    let config: McpConfigJson = read_zip_json_entry(&artifact.cache_path, "config.json")?;
    let joined_steps = config
        .steps
        .joined
        .iter()
        .filter_map(|step| step.name.as_ref().or(step.step_type.as_ref()).cloned())
        .collect();
    let mut data_keys = Vec::new();
    if config.data.inject.is_some() {
        data_keys.push("inject".to_string());
    }
    if config.data.mappings.is_some() {
        data_keys.push("mappings".to_string());
    }
    if config
        .data
        .patches
        .as_ref()
        .is_some_and(McpPatchData::has_any_patch_root)
    {
        data_keys.push("patches".to_string());
    }
    let function_count = config
        .functions
        .values()
        .filter(|function| function.has_declared_config())
        .count();
    let function_coordinates = config
        .functions
        .iter()
        .filter_map(|(name, function)| {
            function
                .version
                .as_ref()
                .map(|version| (name.clone(), version.clone()))
        })
        .collect();

    Ok(McpConfigPlan {
        artifact: ArtifactPlan {
            id: artifact.id.clone(),
            coordinate: artifact.coordinate.clone(),
            repository: artifact.repository.clone(),
            url: artifact.url.clone(),
            cache_path: artifact.cache_path.clone(),
            content_hash: artifact.content_hash,
            downloaded: artifact.downloaded,
            required_for: artifact.required_for.clone(),
            provenance: artifact.provenance.clone(),
        },
        joined_steps,
        function_coordinates,
        function_count,
        data_keys,
        library_count: config.libraries.values().map(Vec::len).sum(),
    })
}
