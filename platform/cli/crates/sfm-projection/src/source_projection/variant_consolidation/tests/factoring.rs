use super::super::consolidate::consolidate;
use super::super::consolidation_options::ConsolidationOptions;
use super::super::selection_rule::SelectionRule;
use super::fixture::options;
use super::fixture::render;
use super::fixture::variant;

#[test]
fn version_variants_share_real_lines_and_group_identical_alternatives() {
    let old = "package example;\nimport legacy.Handler;\npublic class Example {}\n";
    let new = "package example;\nimport modern.Handler;\npublic class Example {}\n";
    let variants = vec![
        variant("old", "1.19.2", false, Some(old)),
        variant("old2", "1.19.4", false, Some(old)),
        variant("new", "26.1.2", false, Some(new)),
    ];
    let result = consolidate(&variants, &options()).unwrap();
    let template = result.template.as_deref().unwrap();
    assert_eq!(template.matches("package example;").count(), 1);
    assert_eq!(template.matches("public class Example {}").count(), 1);
    assert!(template.contains("{% when '1.19.2', '1.19.4' %}"));
    assert_eq!(result.statistics.shared_lines, 2);
    assert_eq!(result.statistics.conditional_regions, 1);
    for variant in &variants {
        assert_eq!(
            render(&result, variant).unwrap().as_bytes(),
            variant.source.as_ref().unwrap()
        );
    }
    let reversed: Vec<_> = variants.into_iter().rev().collect();
    assert_eq!(
        consolidate(&reversed, &options()).unwrap().template,
        result.template
    );
}

#[test]
fn reviewed_feature_changes_are_not_environment_or_snapshot_dispatch() {
    let base = "class Example {\n    common();\n}\n";
    let enabled = "class Example {\n    common();\n    packet();\n}\n";
    let variants = vec![
        variant("released-old", "1.19.2", false, Some(base)),
        variant("dev-old", "1.19.2", true, Some(enabled)),
        variant("released-new", "26.1.2", false, Some(base)),
        variant("dev-new", "26.1.2", true, Some(enabled)),
    ];
    let result = consolidate(&variants, &options()).unwrap();
    let template = result.template.as_deref().unwrap();
    assert!(template.contains("{% if features.packet_computation %}"));
    assert!(!template.contains("case minecraft_version"));
    for forbidden in [
        "environment",
        "preset",
        "projection_key",
        "released-old",
        "dev-old",
    ] {
        assert!(!template.contains(forbidden));
    }
    drop(consolidate(&variants, &ConsolidationOptions::default()).unwrap_err());
}

#[test]
fn one_common_edit_reaches_every_present_context() {
    let variants = vec![
        variant(
            "a",
            "1.19.2",
            false,
            Some("class Example {\nold();\ncommon();\n}\n"),
        ),
        variant(
            "b",
            "26.1.2",
            false,
            Some("class Example {\nnewer();\ncommon();\n}\n"),
        ),
    ];
    let mut result = consolidate(&variants, &options()).unwrap();
    result.template = result
        .template
        .map(|text| text.replace("common();", "commonUpdated();"));
    for variant in &variants {
        let rendered = render(&result, variant).unwrap();
        assert!(rendered.contains("commonUpdated();"));
        assert!(!rendered.contains("common();"));
    }
}

#[test]
fn absence_is_explicit_membership_not_an_empty_source_dispatch() {
    let variants = vec![
        variant("disabled", "1.19.2", false, None),
        variant("enabled", "1.19.2", true, Some("class Packet {}\n")),
    ];
    let result = consolidate(&variants, &options()).unwrap();
    assert_eq!(result.template.as_deref(), Some("class Packet {}\n"));
    assert_eq!(render(&result, &variants[0]), None);
    assert_eq!(
        render(&result, &variants[1]).as_deref(),
        Some("class Packet {}\n")
    );
    assert!(matches!(
        result.membership.decision,
        SelectionRule::Feature { .. }
    ));
    let absent = consolidate(&[variant("absent", "1.19.2", false, None)], &options()).unwrap();
    assert!(absent.template.is_none());
    assert_eq!(absent.membership.decision, SelectionRule::Value(false));
}

#[test]
fn crlf_braces_literal_directives_and_shared_unterminated_tail_survive() {
    let variants = vec![
        variant(
            "a",
            "1.19.2",
            false,
            Some("class Example {\r\nold();\r\nint[][] a = {{1, 2}};\r\n{% literal text %}\r\n}"),
        ),
        variant(
            "b",
            "26.1.2",
            false,
            Some("class Example {\r\nnewer();\r\nint[][] a = {{1, 2}};\r\n{% literal text %}\r\n}"),
        ),
    ];
    let result = consolidate(&variants, &options()).unwrap();
    for variant in &variants {
        let rendered = render(&result, variant).unwrap();
        assert_eq!(rendered.as_bytes(), variant.source.as_ref().unwrap());
        assert!(rendered.ends_with('}'));
    }
}

#[test]
fn repeated_lines_reconstruct_without_whole_file_copies() {
    let variants = vec![
        variant(
            "a",
            "1.19.2",
            false,
            Some("class Example {\n}\nclass Second {\n}\n"),
        ),
        variant(
            "b",
            "26.1.2",
            false,
            Some("class Example {\nnewer();\n}\nclass Second {\nchanged();\n}\n"),
        ),
    ];
    let result = consolidate(&variants, &options()).unwrap();
    assert_eq!(
        result
            .template
            .as_deref()
            .unwrap()
            .matches("class Second {")
            .count(),
        1
    );
    assert!(result.statistics.shared_lines >= 3);
    for variant in &variants {
        assert_eq!(
            render(&result, variant).unwrap().as_bytes(),
            variant.source.as_ref().unwrap()
        );
    }
}
