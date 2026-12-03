use super::assemble_sources::assemble_sources;
use super::consolidated_source::ConsolidatedSource;
use super::consolidation_options::ConsolidationOptions;
use super::prepared_source::prepare_sources;
use super::region_review_report::RegionReviewReport;
use super::reviewed_region_ownership::ReviewedRegionOwnership;
use super::source_variant::SourceVariant;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;

/// Factor line-exact source witnesses without reading or writing any files.
///
/// # Errors
/// Rejects conflicting selector tuples, unsupported source text, unreviewed or
/// ambiguous feature decisions, whole-file dispatch without shared anchors,
/// and changed EOF text that whole-line directives cannot represent exactly.
pub fn consolidate(
    variants: &[SourceVariant],
    options: &ConsolidationOptions,
) -> Result<ConsolidatedSource> {
    let prepared = prepare_sources(variants, options)?;
    let decisions = prepared
        .report
        .regions
        .iter()
        .map(|region| {
            (
                region.id.clone(),
                ReviewedRegionOwnership {
                    allowed_features: options.allowed_features.clone(),
                    ..ReviewedRegionOwnership::default()
                },
            )
        })
        .collect();
    assemble_sources(&prepared, &decisions)
}

/// Preview conditional content and membership without guessing feature owners.
///
/// # Errors
/// Rejects invalid/conflicting witnesses or text that cannot be safely factored.
pub fn preview_regions(variants: &[SourceVariant]) -> Result<RegionReviewReport> {
    Ok(prepare_sources(variants, &ConsolidationOptions::default())?.report)
}

/// Apply explicit decisions to the exact previewed migration input set.
///
/// Every reported region requires one decision, including version-only regions
/// whose owner set can be empty. Subregion splits must cover every witness in
/// order, with no gaps, overlaps, omissions or unwitnessed IDs. These hashes are
/// migration review evidence, not runtime source ownership or an edit-adoption
/// requirement after the core template has been accepted.
///
/// # Errors
/// Rejects stale/tampered reports, missing/extra decisions, invalid partitions,
/// unregistered/ambiguous owners, or non-exact reconstruction.
pub fn consolidate_reviewed(
    variants: &[SourceVariant],
    report: &RegionReviewReport,
    decisions: &BTreeMap<String, ReviewedRegionOwnership>,
) -> Result<ConsolidatedSource> {
    let prepared = prepare_sources(variants, &ConsolidationOptions::default())?;
    ensure!(
        prepared.report == *report,
        "stale or modified source-region review: witnesses, algorithm or region evidence changed"
    );
    assemble_sources(&prepared, decisions)
}
