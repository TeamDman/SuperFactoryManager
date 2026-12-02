use super::JavaInteractionRegionAxisOutput;
use facet::Facet;

pub const JAVA_INTERACTION_REGION_SCHEMA: &str = "sfm.region/1";

#[derive(Facet, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct JavaInteractionRegionOutput {
    pub schema: String,
    pub id: String,
    pub domain_id: String,
    pub representation: String,
    pub bounds: Vec<JavaInteractionRegionAxisOutput>,
    pub edge_policy: String,
    pub semantic_kind: String,
    pub provenance: String,
    pub projection_ids: Vec<String>,
}

impl JavaInteractionRegionOutput {
    #[must_use]
    pub fn start_byte(&self) -> u64 {
        self.bounds.first().map_or(0, |axis| axis.start_inclusive)
    }

    #[must_use]
    pub fn end_byte(&self) -> u64 {
        self.bounds.first().map_or(0, |axis| axis.end_exclusive)
    }
}

pub(super) fn region(
    id: String,
    domain_id: &str,
    start: usize,
    end: usize,
    semantic_kind: String,
    provenance: &str,
    projection_ids: &[String],
) -> JavaInteractionRegionOutput {
    JavaInteractionRegionOutput {
        schema: JAVA_INTERACTION_REGION_SCHEMA.to_owned(),
        id,
        domain_id: domain_id.to_owned(),
        representation: "interval".to_owned(),
        bounds: vec![JavaInteractionRegionAxisOutput {
            start_inclusive: u64::try_from(start).unwrap_or(u64::MAX),
            end_exclusive: u64::try_from(end).unwrap_or(u64::MAX),
        }],
        edge_policy: "half-open".to_owned(),
        semantic_kind,
        provenance: provenance.to_owned(),
        projection_ids: projection_ids.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::JavaInteractionRegionAxisOutput;
    use super::JAVA_INTERACTION_REGION_SCHEMA;
    use super::JavaInteractionRegionOutput;

    #[test]
    fn half_open_regions_do_not_claim_the_end_boundary() {
        let region = JavaInteractionRegionOutput {
            schema: JAVA_INTERACTION_REGION_SCHEMA.to_owned(),
            id: "fixture".to_owned(),
            domain_id: "utf8:fixture".to_owned(),
            representation: "interval".to_owned(),
            bounds: vec![JavaInteractionRegionAxisOutput {
                start_inclusive: 3,
                end_exclusive: 7,
            }],
            edge_policy: "half-open".to_owned(),
            semantic_kind: "java-identifier".to_owned(),
            provenance: "fixture".to_owned(),
            projection_ids: Vec::new(),
        };
        assert!(region.start_byte() <= 3 && 3 < region.end_byte());
        assert!(!(region.start_byte() <= 7 && 7 < region.end_byte()));
    }
}
