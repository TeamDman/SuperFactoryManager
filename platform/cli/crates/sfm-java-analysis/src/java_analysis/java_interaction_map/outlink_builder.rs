use super::JAVA_INTERACTION_OUTLINK_SCHEMA;
use super::JavaInteractionOutlinkOutput;
use super::interaction_ids::stable_id;
use super::outlink_spec::OutlinkSpec;
use std::collections::BTreeSet;

pub(super) struct OutlinkBuilder {
    semantic_generation: u64,
    provenance: String,
    pub(super) values: Vec<JavaInteractionOutlinkOutput>,
    seen: BTreeSet<(String, String, String)>,
}

impl OutlinkBuilder {
    pub(super) fn new(semantic_generation: u64, semantic_fingerprint: &str) -> Self {
        Self {
            semantic_generation,
            provenance: format!("sfm:rust_java_semantics@{semantic_fingerprint}"),
            values: Vec::new(),
            seen: BTreeSet::new(),
        }
    }

    pub(super) fn add(&mut self, spec: OutlinkSpec) -> String {
        let key = (
            spec.source_region_id.clone(),
            spec.destination_region_id.clone(),
            spec.relation_kind.clone(),
        );
        let id = stable_id(
            "outlink",
            &[
                &spec.source_region_id,
                &spec.destination_region_id,
                &spec.relation_kind,
            ],
        );
        if !self.seen.insert(key) {
            return id;
        }
        self.values.push(JavaInteractionOutlinkOutput {
            schema: JAVA_INTERACTION_OUTLINK_SCHEMA.to_owned(),
            id: id.clone(),
            source_region_id: spec.source_region_id,
            destination_region_id: spec.destination_region_id,
            destination_query: spec.destination_query,
            relation_kind: spec.relation_kind,
            intent: "navigate".to_owned(),
            provider_id: "sfm:java_symbols".to_owned(),
            provider_generation: self.semantic_generation,
            reason: spec.reason,
            confidence: spec.confidence,
            completeness: spec.completeness,
            recommended_projection: spec.recommended_projection,
            action_drafts: spec.action_drafts,
            provenance: self.provenance.clone(),
        });
        id
    }
}
