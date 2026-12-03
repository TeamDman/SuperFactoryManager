use super::example::Example;
use super::region_alternative::RegionAlternative;
use super::region_kind::RegionKind;
use super::region_payload::RegionPayload;
use super::region_witness::RegionWitness;
use crate::source_projection::provenance::sha256;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct RegionReview {
    pub id: String,
    pub kind: RegionKind,
    pub before_anchor_sha256: Option<String>,
    pub after_anchor_sha256: Option<String>,
    pub alternatives: Vec<RegionAlternative>,
    pub requires_feature_ownership: bool,
    /// Differing witnessed flag values are candidates, not inferred ownership.
    pub varying_features: BTreeSet<String>,
}

pub const REGION_REVIEW_ALGORITHM: &str = "sfm:line-anchor-region-review@1";

pub(super) fn make_region_review<T>(
    kind: RegionKind,
    examples: &[Example<'_, T>],
    payload: impl Fn(&T) -> RegionPayload,
    before_anchor: Option<&str>,
    after_anchor: Option<&str>,
    input_fingerprint: &str,
) -> RegionReview {
    let mut alternatives = BTreeMap::<RegionPayload, Vec<RegionWitness>>::new();
    let mut version_payloads = BTreeMap::<&str, BTreeSet<RegionPayload>>::new();
    let mut feature_states = BTreeMap::<&str, BTreeSet<bool>>::new();
    for example in examples {
        let value = payload(&example.value);
        version_payloads
            .entry(&example.variant.minecraft_version)
            .or_default()
            .insert(value.clone());
        alternatives.entry(value).or_default().push(RegionWitness {
            id: example.variant.id.clone(),
            minecraft_version: example.variant.minecraft_version.clone(),
            features: example.variant.features.clone(),
        });
        for (feature, enabled) in &example.variant.features {
            feature_states.entry(feature).or_default().insert(*enabled);
        }
    }
    let identity = match kind {
        RegionKind::Membership => "membership".to_owned(),
        RegionKind::Content { ordinal } => format!("content-{ordinal}"),
    };
    RegionReview {
        id: format!(
            "region-{}",
            sha256(
                format!("{REGION_REVIEW_ALGORITHM}\0{input_fingerprint}\0{identity}").as_bytes()
            )
        ),
        kind,
        before_anchor_sha256: before_anchor.map(|anchor| sha256(anchor.as_bytes())),
        after_anchor_sha256: after_anchor.map(|anchor| sha256(anchor.as_bytes())),
        alternatives: alternatives
            .into_iter()
            .map(|(payload, witnesses)| {
                let (bytes, line_count) = match &payload {
                    RegionPayload::Membership(present) => {
                        (if *present { "present" } else { "absent" }, 0)
                    }
                    RegionPayload::Text(text) => {
                        (text.as_str(), text.split_inclusive('\n').count())
                    }
                };
                RegionAlternative {
                    payload_sha256: sha256(bytes.as_bytes()),
                    payload,
                    line_count,
                    witnesses,
                }
            })
            .collect(),
        requires_feature_ownership: version_payloads.values().any(|values| values.len() > 1),
        varying_features: feature_states
            .into_iter()
            .filter(|(_, values)| values.len() > 1)
            .map(|(feature, _)| feature.to_owned())
            .collect(),
    }
}
