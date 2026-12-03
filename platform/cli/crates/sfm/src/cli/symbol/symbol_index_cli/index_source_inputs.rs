use sfm_build::dependency_inventory::SourceStatus;
use sfm_build::dependency_sources::SourcePreflight;
use sfm_java_analysis::java_analysis::DependencySymbolIndexIdentity;
use sfm_java_analysis::java_analysis::DependencySymbolIndexInputStatus;
use sfm_java_analysis::java_analysis::DependencySymbolIndexSourceInput;

pub(super) fn source_inputs(
    identity: &DependencySymbolIndexIdentity,
    preflight: &SourcePreflight,
) -> eyre::Result<Vec<DependencySymbolIndexSourceInput>> {
    let mut inputs = Vec::new();
    for component in &preflight.components {
        let (dependency_id, component_id) = component.target.split_once('/').ok_or_else(|| {
            eyre::eyre!(
                "dependency source target `{}` is not dependency/component",
                component.target
            )
        })?;
        if component.providers.is_empty() {
            inputs.push(DependencySymbolIndexSourceInput {
                dependency: dependency_id.to_owned(),
                component: component_id.to_owned(),
                provider: "<none>".to_owned(),
                portable_origin: format!("dependency/{}/<none>", component.target),
                fingerprint: "unavailable:no-source-provider".to_owned(),
                status: DependencySymbolIndexInputStatus::Unavailable,
            });
            continue;
        }
        for provider in &component.providers {
            let semantic_provider = identity
                .projection
                .effective_lock
                .dependencies
                .iter()
                .find(|dependency| dependency.id == dependency_id)
                .and_then(|dependency| {
                    dependency
                        .components
                        .iter()
                        .find(|candidate| candidate.id == component_id)
                })
                .and_then(|component| component.preferred_provider.as_ref())
                .ok_or_else(|| {
                    eyre::eyre!(
                        "dependency index identity omitted preferred provider for {dependency_id}/{component_id}"
                    )
                })?;
            let semantic_json = facet_json::to_string(semantic_provider)?;
            inputs.push(DependencySymbolIndexSourceInput {
                dependency: dependency_id.to_owned(),
                component: component_id.to_owned(),
                provider: provider.id.clone(),
                portable_origin: format!(
                    "dependency/{}/{}/{}",
                    dependency_id, component_id, provider.id
                ),
                fingerprint: format!("blake3:{}", blake3::hash(semantic_json.as_bytes()).to_hex()),
                status: source_input_status(provider.status),
            });
        }
    }
    Ok(inputs)
}

const fn source_input_status(status: SourceStatus) -> DependencySymbolIndexInputStatus {
    match status {
        SourceStatus::Acquired => DependencySymbolIndexInputStatus::Ready,
        SourceStatus::Stale => DependencySymbolIndexInputStatus::Stale,
        SourceStatus::Missing | SourceStatus::Partial => DependencySymbolIndexInputStatus::Missing,
        SourceStatus::NoneDeclared => DependencySymbolIndexInputStatus::Unavailable,
    }
}
