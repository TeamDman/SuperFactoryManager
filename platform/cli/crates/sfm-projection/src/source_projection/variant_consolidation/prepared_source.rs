use super::consolidation_options::ConsolidationOptions;
use super::consolidation_stats::ConsolidationStats;
use super::context_selector::selector;
use super::example::Example;
use super::factor_sources::factor_sources;
use super::region_kind::RegionKind;
use super::region_payload::RegionPayload;
use super::region_review::REGION_REVIEW_ALGORITHM;
use super::region_review::make_region_review;
use super::region_review_report::RegionReviewReport;
use super::source_piece::SourcePiece;
use super::source_variant::SourceVariant;
use super::validate_witnesses::validate_and_order;
use crate::source_projection::provenance::sha256;
use eyre::Result;
use std::collections::BTreeSet;

pub(super) struct PreparedSource<'a> {
    pub(super) ordered: Vec<&'a SourceVariant>,
    pub(super) presence: Vec<Example<'a, bool>>,
    pub(super) pieces: Vec<SourcePiece<'a>>,
    pub(super) report: RegionReviewReport,
    pub(super) statistics: ConsolidationStats,
}

pub(super) fn prepare_sources<'a>(
    variants: &'a [SourceVariant],
    options: &ConsolidationOptions,
) -> Result<PreparedSource<'a>> {
    let ordered = validate_and_order(variants, options)?;
    let present: Vec<_> = ordered
        .iter()
        .copied()
        .filter(|variant| variant.source.is_some())
        .collect();
    let distinct: BTreeSet<_> = present
        .iter()
        .filter_map(|variant| variant.source.as_deref())
        .collect();
    let presence: Vec<_> = ordered
        .iter()
        .map(|variant| Example {
            variant,
            value: variant.source.is_some(),
        })
        .collect();
    let mut report = RegionReviewReport {
        algorithm: REGION_REVIEW_ALGORITHM.to_owned(),
        input_fingerprint: input_fingerprint(variants),
        regions: Vec::new(),
    };
    if presence
        .iter()
        .any(|example| example.value != presence[0].value)
    {
        report.regions.push(make_region_review(
            RegionKind::Membership,
            &presence,
            |value| RegionPayload::Membership(*value),
            None,
            None,
            &report.input_fingerprint,
        ));
    }
    let pieces = if present.is_empty() {
        Vec::new()
    } else {
        factor_sources(&present, distinct.len(), &mut report)?
    };
    Ok(PreparedSource {
        ordered,
        presence,
        pieces,
        report,
        statistics: ConsolidationStats {
            input_contexts: variants.len(),
            present_contexts: present.len(),
            distinct_sources: distinct.len(),
            ..ConsolidationStats::default()
        },
    })
}

pub(super) fn input_fingerprint(variants: &[SourceVariant]) -> String {
    let mut ordered: Vec<_> = variants.iter().collect();
    ordered.sort_by(|left, right| {
        selector(left)
            .cmp(&selector(right))
            .then_with(|| left.id.cmp(&right.id))
    });
    let mut bytes = Vec::new();
    append_fingerprint_field(&mut bytes, REGION_REVIEW_ALGORITHM.as_bytes());
    for variant in ordered {
        append_fingerprint_field(&mut bytes, variant.id.as_bytes());
        append_fingerprint_field(&mut bytes, variant.minecraft_version.as_bytes());
        for (feature, enabled) in &variant.features {
            append_fingerprint_field(&mut bytes, feature.as_bytes());
            bytes.push(u8::from(*enabled));
        }
        bytes.push(0);
        if let Some(source) = &variant.source {
            bytes.push(1);
            append_fingerprint_field(&mut bytes, sha256(source).as_bytes());
        } else {
            bytes.push(0);
        }
    }
    sha256(&bytes)
}

fn append_fingerprint_field(output: &mut Vec<u8>, value: &[u8]) {
    output.extend_from_slice(value.len().to_string().as_bytes());
    output.push(b':');
    output.extend_from_slice(value);
}
