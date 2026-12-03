use super::rules::audit;
use super::rules::is_violation;
use super::rules::violation_callee;
use crate::source_audit::AuditWarningDetail;

#[test]
fn warns_when_a_suspicious_receiver_cannot_be_resolved() {
    let warnings = audit(
        r#"
            package example;
            final class Example {
                void render() {
                    minecraft.font.draw(null, "a", 0, 0, 0);
                }
            }
            "#,
    );
    assert_eq!(warnings.len(), 1);
    assert!(matches!(
        &warnings[0].detail,
        AuditWarningDetail::UnresolvedAuditRuleCall {
            call_site,
            ..
        } if call_site.member == "draw" && call_site.receiver_expression == "minecraft.font"
    ));
}

#[test]
fn resolves_static_and_cast_receivers_without_confusing_other_types() {
    let warnings = audit(
        r#"
            package example;
            import net.minecraft.client.gui.Font;
            final class Example {
                void render(Object value) {
                    Font.draw(null, "static", 0, 0, 0);
                    net.minecraft.client.gui.Font.draw(null, "fully qualified", 0, 0, 0);
                    ((Font) value).draw(null, "cast", 0, 0, 0);
                }
            }
            "#,
    );
    assert_eq!(warnings.len(), 3);
    assert!(warnings.iter().all(is_violation), "warnings: {warnings:?}");
}

#[test]
fn exact_constructor_descriptor_matches_literal_arguments() {
    let warnings = audit(
        r"
            package example;
            final class Example {
                void render() {
                    new StringView(1, 2);
                }
            }
            ",
    );
    assert_eq!(warnings.len(), 1);
    assert!(
        violation_callee(&warnings[0])
            .is_some_and(|callee| callee.contains("example.StringView <init> (II)"))
    );
}

#[test]
fn reports_an_arborium_parse_gap_without_skipping_matching_calls() {
    let warnings = audit(
        r#"
            package example;
            import net.minecraft.client.gui.Font;
            final class Example {
                void render(Font font) { font.draw(null, "a", 0, 0, 0); }
            "#,
    );
    assert_eq!(warnings.len(), 2);
    assert!(warnings.iter().any(|warning| matches!(
        &warning.detail,
        AuditWarningDetail::AuditRuleParseFailure { .. }
    )));
    assert!(warnings.iter().any(is_violation));
}
