use std::collections::BTreeMap;

pub(in crate::jar_build::engine) fn resolve_mapping_settings(
    properties: &BTreeMap<String, String>,
    minecraft_version: &str,
) -> (String, String) {
    if let (Some(channel), Some(version)) = (
        properties.get("mapping_channel"),
        properties.get("mapping_version"),
    ) {
        return (channel.clone(), version.clone());
    }

    if let (Some(parchment_minecraft), Some(parchment_version)) = (
        properties.get("neogradle.subsystems.parchment.minecraftVersion"),
        properties.get("neogradle.subsystems.parchment.mappingsVersion"),
    ) {
        return (
            "parchment".to_string(),
            format!("{parchment_version}-{parchment_minecraft}"),
        );
    }

    ("official".to_string(), minecraft_version.to_string())
}
