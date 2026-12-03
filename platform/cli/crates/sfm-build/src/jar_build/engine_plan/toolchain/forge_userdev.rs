use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::ForgeUserdevConfig;
use crate::jar_build::engine::ForgeUserdevPlan;
use crate::jar_build::engine::StringList;
use crate::jar_build::engine::engine_mappings_compare_artifacts::read_zip_json_entry;
use eyre::Result;

pub(in crate::jar_build::engine) fn read_forge_userdev(
    artifact: &ArtifactPlan,
) -> Result<ForgeUserdevPlan> {
    let config: ForgeUserdevConfig = read_zip_json_entry(&artifact.cache_path, "config.json")?;
    let binpatcher = config
        .binpatcher
        .as_ref()
        .and_then(|binpatcher| binpatcher.version.clone());
    let modules = config.modules;
    let libraries = config.libraries;
    let module_count = modules.len();
    let library_count = libraries.len();
    let test_libraries = config.test_libraries;
    let run_configs = config.runs.keys().cloned().collect();

    Ok(ForgeUserdevPlan {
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
        spec: config.spec,
        mcp: config.mcp,
        neo_form: config.neo_form,
        sources: config.sources,
        universal: config.universal,
        binpatcher,
        patches: config.patches,
        patches_original_prefix: config.patches_original_prefix,
        patches_modified_prefix: config.patches_modified_prefix,
        access_transformers: config.ats.map_or_else(Vec::new, StringList::into_vec),
        side_strippers: config.sass.map_or_else(Vec::new, StringList::into_vec),
        modules,
        libraries,
        module_count,
        library_count,
        test_libraries,
        run_configs,
    })
}
