use super::consolidated_source::ConsolidatedSource;
use super::source_variant::SourceVariant;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::render_java_source;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;

pub(super) fn verify_reconstruction(
    result: &ConsolidatedSource,
    variants: &[&SourceVariant],
) -> Result<()> {
    for variant in variants {
        ensure!(
            result
                .membership
                .includes(&variant.minecraft_version, &variant.features)?
                == variant.source.is_some(),
            "consolidated membership does not reconstruct witness '{}'",
            variant.id
        );
        let Some(expected) = &variant.source else {
            continue;
        };
        let context = ProjectionContext {
            mod_version: None,
            minecraft_version: variant.minecraft_version.clone(),
            preset: "consolidation-validation".to_owned(),
            environment: "dev".to_owned(),
            projection_key: variant.id.clone(),
            features: variant.features.clone(),
            targets: BTreeMap::new(),
        };
        let rendered = render_java_source(
            result.template.as_deref().ok_or_else(|| {
                eyre::eyre!("source witness {} has no consolidated template", variant.id)
            })?,
            &context,
        )?;
        ensure!(
            rendered.as_bytes() == expected,
            "consolidated template does not reconstruct witness '{}' byte-for-byte",
            variant.id
        );
    }
    Ok(())
}
