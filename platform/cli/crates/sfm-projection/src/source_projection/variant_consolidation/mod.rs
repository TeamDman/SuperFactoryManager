//! Migration-time factoring of witnessed sources into genuinely shared text.
//!
//! Historical inputs are examples for this pure authoring operation, never
//! production renderer routes. Version changes become small grouped cases;
//! same-version changes must have explicitly reviewed feature ownership.

mod assemble_sources;
mod consolidate;
mod consolidated_source;
mod consolidation_options;
mod consolidation_stats;
mod context_selector;
mod emit_text_rule;
mod example;
mod factor_sources;
mod membership_rule;
mod prepared_source;
mod region_alternative;
mod region_boundary;
mod region_kind;
mod region_payload;
mod region_review;
mod region_review_report;
mod region_witness;
mod reviewed_line_range;
mod reviewed_region_ownership;
mod reviewed_subregion;
mod selection_rule;
mod source_piece;
mod source_variant;
#[cfg(test)]
mod tests;
mod validate_witnesses;
mod verify_reconstruction;
mod version_case;

pub use consolidate::consolidate;
pub use consolidate::consolidate_reviewed;
pub use consolidate::preview_regions;
pub use consolidated_source::ConsolidatedSource;
pub use consolidation_options::ConsolidationOptions;
pub use consolidation_stats::ConsolidationStats;
pub use membership_rule::MembershipRule;
pub use region_alternative::RegionAlternative;
pub use region_kind::RegionKind;
pub use region_payload::RegionPayload;
pub use region_review::REGION_REVIEW_ALGORITHM;
pub use region_review::RegionReview;
pub use region_review_report::RegionReviewReport;
pub use region_witness::RegionWitness;
pub use reviewed_line_range::ReviewedLineRange;
pub use reviewed_region_ownership::ReviewedRegionOwnership;
pub use reviewed_subregion::ReviewedSubregion;
pub use selection_rule::SelectionRule;
pub use source_variant::SourceVariant;
pub use version_case::VersionCase;
