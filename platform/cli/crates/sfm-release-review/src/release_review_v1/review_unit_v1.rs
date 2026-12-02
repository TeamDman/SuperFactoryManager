use super::ChangeOperationV1;
use super::SurfaceKindV1;
use super::Utf8RangeV1;
use super::relative_path::optional_path;
use super::validate_contract_values::optional_text;
use super::validate_contract_values::require_text;
use eyre::Result;
use eyre::eyre;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct ReviewUnitV1 {
    pub id: String,
    pub lane_id: String,
    pub operation: ChangeOperationV1,
    #[facet(skip_serializing_if = Option::is_none)]
    pub path_before: Option<String>,
    #[facet(skip_serializing_if = Option::is_none)]
    pub path_after: Option<String>,
    #[facet(skip_serializing_if = Option::is_none)]
    pub before_document_revision_id: Option<String>,
    #[facet(skip_serializing_if = Option::is_none)]
    pub after_document_revision_id: Option<String>,
    pub before_ranges: Vec<Utf8RangeV1>,
    pub after_ranges: Vec<Utf8RangeV1>,
    pub language: String,
    pub surface_kind: SurfaceKindV1,
    #[facet(skip_serializing_if = Option::is_none)]
    pub semantic_key: Option<String>,
    #[facet(skip_serializing_if = Option::is_none)]
    pub limitation: Option<String>,
    pub producer_id: String,
    pub producer_generation: String,
}

pub(super) fn validate_review_unit(unit: &ReviewUnitV1) -> Result<()> {
    require_text(&unit.id, "reviewUnit.id")?;
    require_text(&unit.lane_id, "reviewUnit.laneId")?;
    optional_path(unit.path_before.as_deref(), "reviewUnit.pathBefore")?;
    optional_path(unit.path_after.as_deref(), "reviewUnit.pathAfter")?;
    if unit.path_before.is_none() && unit.path_after.is_none() {
        return Err(eyre!("a review unit requires a before or after path"));
    }
    optional_text(
        unit.before_document_revision_id.as_deref(),
        "reviewUnit.beforeDocumentRevisionId",
    )?;
    optional_text(
        unit.after_document_revision_id.as_deref(),
        "reviewUnit.afterDocumentRevisionId",
    )?;
    for range in unit.before_ranges.iter().chain(&unit.after_ranges) {
        if range.end_byte < range.start_byte {
            return Err(eyre!("UTF-8 range must be forward and non-negative"));
        }
    }
    require_text(&unit.language, "reviewUnit.language")?;
    optional_text(unit.semantic_key.as_deref(), "reviewUnit.semanticKey")?;
    optional_text(unit.limitation.as_deref(), "reviewUnit.limitation")?;
    require_text(&unit.producer_id, "reviewUnit.producerId")?;
    require_text(&unit.producer_generation, "reviewUnit.producerGeneration")?;
    if unit.surface_kind == SurfaceKindV1::Unsupported && unit.limitation.is_none() {
        return Err(eyre!("an unsupported review unit requires a limitation"));
    }
    Ok(())
}

pub(super) fn canonical_unit_path(unit: &ReviewUnitV1) -> &str {
    unit.path_after
        .as_deref()
        .or(unit.path_before.as_deref())
        .unwrap_or("")
}

pub(super) fn first_range_start(unit: &ReviewUnitV1) -> usize {
    unit.after_ranges
        .first()
        .or_else(|| unit.before_ranges.first())
        .map_or(0, |range| range.start_byte)
}
