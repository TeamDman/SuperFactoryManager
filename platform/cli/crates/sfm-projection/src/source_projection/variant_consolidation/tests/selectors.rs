use super::super::consolidate::consolidate;
use super::super::consolidation_options::ConsolidationOptions;
use super::fixture::options;
use super::fixture::variant;
use std::collections::BTreeSet;

#[test]
fn conflicting_and_ambiguous_selectors_fail_closed() {
    let variants = vec![
        variant("a", "1.19.2", false, Some("class Example {}\n")),
        variant("b", "1.19.2", false, Some("class Different {}\n")),
    ];
    assert!(
        consolidate(&variants, &options())
            .unwrap_err()
            .to_string()
            .contains("identical selectors")
    );
    let mut variants = vec![
        variant("off", "1.19.2", false, Some("class Example {\n}\n")),
        variant(
            "on",
            "1.19.2",
            true,
            Some("class Example {\npacket();\n}\n"),
        ),
    ];
    for variant in &mut variants {
        variant.features.insert(
            "other_feature".to_owned(),
            variant.features["packet_computation"],
        );
    }
    let owners = ConsolidationOptions {
        allowed_features: BTreeSet::from([
            "packet_computation".to_owned(),
            "other_feature".to_owned(),
        ]),
    };
    assert!(
        consolidate(&variants, &owners)
            .unwrap_err()
            .to_string()
            .contains("ambiguous correlated")
    );
    consolidate(&variants, &options()).unwrap();
}

#[test]
fn changed_unterminated_tail_and_unshared_dispatch_are_rejected() {
    let variants = vec![
        variant("a", "1.19.2", false, Some("shared();\nold();")),
        variant("b", "26.1.2", false, Some("shared();\nnewer();")),
    ];
    assert!(
        consolidate(&variants, &options())
            .unwrap_err()
            .to_string()
            .contains("final newline")
    );
    let variants = vec![
        variant("a", "1.19.2", false, Some("old();\n")),
        variant("b", "26.1.2", false, Some("newer();\n")),
    ];
    assert!(
        consolidate(&variants, &options())
            .unwrap_err()
            .to_string()
            .contains("whole-file dispatch")
    );
}

#[test]
fn unknown_contexts_are_not_nearest_variant_fallbacks() {
    let variants = vec![
        variant("a", "1.19.2", false, Some("class Example {\nold();\n}\n")),
        variant("b", "26.1.2", false, Some("class Example {\nnewer();\n}\n")),
    ];
    let result = consolidate(&variants, &options()).unwrap();
    drop(
        result
            .membership
            .includes("1.20.1", &variants[0].features)
            .unwrap_err(),
    );
    let mut unseen = variants[0].features.clone();
    unseen.insert("packet_computation".to_owned(), true);
    drop(result.membership.includes("1.19.2", &unseen).unwrap_err());
    let identity = consolidate(
        &[variant(
            "identity",
            "1.19.2",
            false,
            Some("class Example {}\n"),
        )],
        &options(),
    )
    .unwrap();
    assert!(identity.membership.includes("1.19.2", &unseen).unwrap());
    unseen.insert("unknown_feature".to_owned(), true);
    drop(identity.membership.includes("1.19.2", &unseen).unwrap_err());
}
