use super::super::consolidated_source::ConsolidatedSource;
use super::super::consolidation_options::ConsolidationOptions;
use super::super::region_review_report::RegionReviewReport;
use super::super::reviewed_region_ownership::ReviewedRegionOwnership;
use super::super::source_variant::SourceVariant;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::render_java_source;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

pub(super) fn variant(
    id: &str,
    version: &str,
    enabled: bool,
    source: Option<&str>,
) -> SourceVariant {
    SourceVariant {
        id: id.to_owned(),
        minecraft_version: version.to_owned(),
        features: BTreeMap::from([("packet_computation".to_owned(), enabled)]),
        source: source.map(|source| source.as_bytes().to_vec()),
    }
}

pub(super) fn options() -> ConsolidationOptions {
    ConsolidationOptions {
        allowed_features: BTreeSet::from(["packet_computation".to_owned()]),
    }
}

pub(super) fn decisions(
    report: &RegionReviewReport,
    owner: &str,
) -> BTreeMap<String, ReviewedRegionOwnership> {
    report
        .regions
        .iter()
        .map(|region| {
            (
                region.id.clone(),
                ReviewedRegionOwnership {
                    allowed_features: if owner.is_empty() {
                        BTreeSet::new()
                    } else {
                        BTreeSet::from([owner.to_owned()])
                    },
                    ..ReviewedRegionOwnership::default()
                },
            )
        })
        .collect()
}

pub(super) fn render(result: &ConsolidatedSource, variant: &SourceVariant) -> Option<String> {
    if !result
        .membership
        .includes(&variant.minecraft_version, &variant.features)
        .unwrap()
    {
        return None;
    }
    Some(
        render_java_source(
            result.template.as_deref().unwrap(),
            &ProjectionContext {
                mod_version: None,
                minecraft_version: variant.minecraft_version.clone(),
                preset: "test".to_owned(),
                environment: "dev".to_owned(),
                projection_key: variant.id.clone(),
                features: variant.features.clone(),
                targets: BTreeMap::new(),
            },
        )
        .unwrap(),
    )
}
