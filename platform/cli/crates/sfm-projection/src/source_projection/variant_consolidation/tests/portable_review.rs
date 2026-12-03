use super::super::consolidate::consolidate_reviewed;
use super::super::consolidate::preview_regions;
use super::super::prepared_source::input_fingerprint;
use super::super::region_kind::RegionKind;
use super::super::region_payload::RegionPayload;
use super::super::region_review_report::RegionReviewReport;
use super::super::reviewed_region_ownership::ReviewedRegionOwnership;
use super::fixture::decisions;
use super::fixture::render;
use super::fixture::variant;
use super::reviewed_regions::split_fixture;
use std::collections::BTreeMap;

#[test]
fn duplicate_equivalent_selector_ids_do_not_make_review_input_order_sensitive() {
    let variants = vec![
        variant("z", "1.19.2", false, Some("class Example {\nold();\n}\n")),
        variant("a", "1.19.2", false, Some("class Example {\nold();\n}\n")),
        variant("b", "26.1.2", false, Some("class Example {\nnewer();\n}\n")),
    ];
    let report = preview_regions(&variants).unwrap();
    let reversed: Vec<_> = variants.iter().cloned().rev().collect();
    assert_eq!(preview_regions(&reversed).unwrap(), report);
    let choices = decisions(&report, "");
    assert_eq!(
        consolidate_reviewed(&variants, &report, &choices)
            .unwrap()
            .template,
        consolidate_reviewed(&reversed, &report, &choices)
            .unwrap()
            .template
    );
}

#[test]
fn portable_review_roundtrip_preserves_fingerprints_and_actual_reconstruction() {
    let (variants, report, choices) = split_fixture();
    let report_json = facet_json::to_string_pretty(&report).unwrap();
    let decoded_report: RegionReviewReport = facet_json::from_str(&report_json).unwrap();
    let choices_json = facet_json::to_string_pretty(&choices).unwrap();
    let decoded_choices: BTreeMap<String, ReviewedRegionOwnership> =
        facet_json::from_str(&choices_json).unwrap();
    assert_eq!(decoded_report, report);
    assert_eq!(decoded_choices, choices);
    assert_eq!(
        decoded_report.input_fingerprint,
        input_fingerprint(&variants)
    );
    let result = consolidate_reviewed(&variants, &decoded_report, &decoded_choices).unwrap();
    for variant in &variants {
        assert_eq!(
            render(&result, variant).unwrap().as_bytes(),
            variant.source.as_ref().unwrap()
        );
    }
    facet_json::from_str::<RegionReviewReport>(&report_json.replacen(
        '{',
        "{\"unexpected\":true,",
        1,
    ))
    .unwrap_err();
    facet_json::from_str::<ReviewedRegionOwnership>(
        r#"{"allowed_features":[],"subregions":[],"unexpected":true}"#,
    )
    .unwrap_err();
}

#[test]
fn portable_region_kinds_and_payloads_have_explicit_stable_tags() {
    let membership: RegionKind = facet_json::from_str(r#"{"kind":"membership"}"#).unwrap();
    let content: RegionKind = facet_json::from_str(r#"{"kind":"content","ordinal":7}"#).unwrap();
    assert_eq!(membership, RegionKind::Membership);
    assert_eq!(content, RegionKind::Content { ordinal: 7 });
    let presence: RegionPayload =
        facet_json::from_str(r#"{"kind":"membership","value":true}"#).unwrap();
    let text: RegionPayload = facet_json::from_str(r#"{"kind":"text","value":"line\n"}"#).unwrap();
    assert_eq!(presence, RegionPayload::Membership(true));
    assert_eq!(text, RegionPayload::Text("line\n".to_owned()));
    for payload in [presence, text] {
        let encoded = facet_json::to_string(&payload).unwrap();
        assert_eq!(
            facet_json::from_str::<RegionPayload>(&encoded).unwrap(),
            payload
        );
        assert!(encoded.contains("\"kind\""));
        assert!(encoded.contains("\"value\""));
    }
}
