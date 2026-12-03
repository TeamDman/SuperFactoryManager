use super::super::consolidate::consolidate;
use super::super::consolidate::consolidate_reviewed;
use super::super::consolidate::preview_regions;
use super::super::consolidation_options::ConsolidationOptions;
use super::super::region_kind::RegionKind;
use super::super::region_payload::RegionPayload;
use super::super::region_review_report::RegionReviewReport;
use super::super::reviewed_line_range::ReviewedLineRange;
use super::super::reviewed_region_ownership::ReviewedRegionOwnership;
use super::super::reviewed_subregion::ReviewedSubregion;
use super::super::selection_rule::SelectionRule;
use super::super::source_variant::SourceVariant;
use super::fixture::decisions;
use super::fixture::render;
use super::fixture::variant;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

#[test]
fn reviewed_regions_assign_distinct_owners_despite_correlated_witness_flags() {
    let mut variants = vec![
        variant(
            "off",
            "1.19.2",
            false,
            Some("class Example {\ncommon();\nbetween();\n}\n"),
        ),
        variant(
            "on",
            "1.19.2",
            true,
            Some("class Example {\ncommon();\npacket();\nbetween();\nconsole();\n}\n"),
        ),
    ];
    for variant in &mut variants {
        variant.features.insert(
            "console_tools".to_owned(),
            variant.features["packet_computation"],
        );
    }
    let broad = ConsolidationOptions {
        allowed_features: BTreeSet::from([
            "packet_computation".to_owned(),
            "console_tools".to_owned(),
        ]),
    };
    drop(consolidate(&variants, &broad).unwrap_err());
    let report = preview_regions(&variants).unwrap();
    assert_eq!(report.regions.len(), 2);
    let mut decisions = BTreeMap::new();
    for region in &report.regions {
        assert!(region.requires_feature_ownership);
        assert_eq!(region.varying_features.len(), 2);
        assert!(region.before_anchor_sha256.is_some());
        assert!(region.after_anchor_sha256.is_some());
        let owner = if region.alternatives.iter().any(|alternative| {
            matches!(&alternative.payload, RegionPayload::Text(text) if text.contains("packet();"))
        }) { "packet_computation" } else { "console_tools" };
        decisions.insert(
            region.id.clone(),
            ReviewedRegionOwnership {
                allowed_features: BTreeSet::from([owner.to_owned()]),
                ..ReviewedRegionOwnership::default()
            },
        );
    }
    let result = consolidate_reviewed(&variants, &report, &decisions).unwrap();
    let template = result.template.as_deref().unwrap();
    assert!(template.contains("{% if features.packet_computation %}"));
    assert!(template.contains("{% if features.console_tools %}"));
    for variant in &variants {
        assert_eq!(
            render(&result, variant).unwrap().as_bytes(),
            variant.source.as_ref().unwrap()
        );
    }
}

#[test]
fn reviewed_membership_owner_is_independent_from_content_owner() {
    let mut variants = vec![
        variant("absent", "1.19.2", false, None),
        variant("base", "1.19.2", true, Some("class Example {\n}\n")),
        variant(
            "console",
            "1.19.2",
            true,
            Some("class Example {\nconsole();\n}\n"),
        ),
    ];
    for variant in &mut variants {
        variant
            .features
            .insert("console_tools".to_owned(), variant.id == "console");
    }
    let report = preview_regions(&variants).unwrap();
    assert!(matches!(report.regions[0].kind, RegionKind::Membership));
    let choices: BTreeMap<_, _> = report
        .regions
        .iter()
        .map(|region| {
            let owner = if matches!(region.kind, RegionKind::Membership) {
                "packet_computation"
            } else {
                "console_tools"
            };
            (
                region.id.clone(),
                ReviewedRegionOwnership {
                    allowed_features: BTreeSet::from([owner.to_owned()]),
                    ..ReviewedRegionOwnership::default()
                },
            )
        })
        .collect();
    let result = consolidate_reviewed(&variants, &report, &choices).unwrap();
    assert!(
        matches!(&result.membership.decision, SelectionRule::Feature { feature, .. } if feature == "packet_computation")
    );
    assert!(
        !result
            .template
            .as_deref()
            .unwrap()
            .contains("features.packet_computation")
    );
    assert_eq!(render(&result, &variants[0]), None);
}

pub(super) fn split_fixture() -> (
    Vec<SourceVariant>,
    RegionReviewReport,
    BTreeMap<String, ReviewedRegionOwnership>,
) {
    let mut variants = vec![
        variant("off", "1.19.2", false, Some("class Example {\n}\n")),
        variant(
            "on",
            "1.19.2",
            true,
            Some("class Example {\npacket();\nconsole();\n}\n"),
        ),
    ];
    for variant in &mut variants {
        variant.features.insert(
            "console_tools".to_owned(),
            variant.features["packet_computation"],
        );
    }
    let report = preview_regions(&variants).unwrap();
    assert_eq!(report.regions.len(), 1);
    let choices = BTreeMap::from([(
        report.regions[0].id.clone(),
        ReviewedRegionOwnership {
            allowed_features: BTreeSet::new(),
            subregions: vec![
                ReviewedSubregion {
                    allowed_features: BTreeSet::from(["packet_computation".to_owned()]),
                    witness_lines: BTreeMap::from([
                        ("off".to_owned(), ReviewedLineRange { start: 0, end: 0 }),
                        ("on".to_owned(), ReviewedLineRange { start: 0, end: 1 }),
                    ]),
                },
                ReviewedSubregion {
                    allowed_features: BTreeSet::from(["console_tools".to_owned()]),
                    witness_lines: BTreeMap::from([
                        ("off".to_owned(), ReviewedLineRange { start: 0, end: 0 }),
                        ("on".to_owned(), ReviewedLineRange { start: 1, end: 2 }),
                    ]),
                },
            ],
        },
    )]);
    (variants, report, choices)
}

#[test]
fn explicit_subregions_partition_adjacent_features_without_a_catchall() {
    let (variants, report, choices) = split_fixture();
    let result = consolidate_reviewed(&variants, &report, &choices).unwrap();
    assert_eq!(result.statistics.conditional_regions, 2);
    let template = result.template.as_deref().unwrap();
    assert!(template.contains("features.packet_computation"));
    assert!(template.contains("features.console_tools"));
    for variant in &variants {
        assert_eq!(
            render(&result, variant).unwrap().as_bytes(),
            variant.source.as_ref().unwrap()
        );
    }
}

#[test]
fn stale_or_modified_review_and_missing_extra_decisions_are_rejected() {
    let variants = vec![
        variant("a", "1.19.2", false, Some("class Example {\nold();\n}\n")),
        variant("b", "26.1.2", false, Some("class Example {\nnewer();\n}\n")),
    ];
    let report = preview_regions(&variants).unwrap();
    let choices = decisions(&report, "");
    consolidate_reviewed(&variants, &report, &choices).unwrap();
    let reversed: Vec<_> = variants.iter().cloned().rev().collect();
    assert_eq!(preview_regions(&reversed).unwrap(), report);
    let mut changed = variants.clone();
    changed[0].source = Some(b"class Example {\nchanged();\n}\n".to_vec());
    assert!(
        consolidate_reviewed(&changed, &report, &choices)
            .unwrap_err()
            .to_string()
            .contains("stale or modified")
    );
    let mut forged = report.clone();
    forged.regions[0].alternatives[0].payload_sha256 = "wrong".to_owned();
    drop(consolidate_reviewed(&variants, &forged, &choices).unwrap_err());
    drop(consolidate_reviewed(&variants, &report, &BTreeMap::new()).unwrap_err());
    let mut extra = choices;
    extra.insert(
        "unknown-region".to_owned(),
        ReviewedRegionOwnership::default(),
    );
    drop(consolidate_reviewed(&variants, &report, &extra).unwrap_err());
}

#[test]
fn invalid_subregion_ranges_and_parent_catchall_are_rejected() {
    let (variants, report, original) = split_fixture();
    for failure in 0..5 {
        let mut choices = original.clone();
        let owner = choices.values_mut().next().unwrap();
        match failure {
            0 => {
                owner.subregions[1]
                    .witness_lines
                    .get_mut("on")
                    .unwrap()
                    .start = 0;
            }
            1 => {
                owner.subregions[1].witness_lines.get_mut("on").unwrap().end = 3;
            }
            2 => {
                owner.subregions.pop();
            }
            3 => {
                owner.subregions[0].witness_lines.remove("off");
            }
            4 => {
                owner
                    .allowed_features
                    .insert("packet_computation".to_owned());
            }
            _ => unreachable!(),
        }
        assert!(
            consolidate_reviewed(&variants, &report, &choices).is_err(),
            "accepted invalid split {failure}"
        );
    }
}
