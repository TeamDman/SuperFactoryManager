#[cfg(test)]
use super::super::audit_java_font_render_surface;
use super::super::audit_rules::AuditRules;
use super::super::caller::Caller;
use crate::source_audit::AuditWarning;
use crate::source_audit::AuditWarningDetail;
use crate::source_audit::BranchSourceAuditReport;
use crate::source_audit::SourceLineCount;
use crate::source_audit::source_problem::SourceProblem;

const RULES: &str = r"
        DENY CALL net.minecraft.client.gui.Font draw *
        DENY CALL net.minecraft.client.gui.GuiGraphics drawString *
        DENY CALL net.minecraft.client.gui.screens.Screen drawString *
        DENY CALL net.minecraft.client.gui.screens.Screen drawCenteredString *
        DENY CALL example.StringView <init> (II)V
        PERMIT CALLER ca.teamdman.sfm.client.screen.SFMFontUtils * *
    ";

pub(super) fn audit(source: &str) -> Vec<AuditWarning> {
    let rules = AuditRules::parse(RULES).expect("rules should parse");
    let mut report = BranchSourceAuditReport::new("1.19.2");
    audit_java_font_render_surface(
        &mut report,
        "1.19.2",
        "platform/minecraft/src/main/java/ca/teamdman/sfm/Example.java",
        SourceLineCount::from_text(source),
        source,
        &rules,
    )
    .expect("source should parse");
    report
        .problems
        .iter()
        .map(SourceProblem::audit_warning)
        .collect()
}

pub(super) fn is_violation(warning: &AuditWarning) -> bool {
    matches!(
        &warning.detail,
        AuditWarningDetail::AuditRuleViolation { .. }
    )
}

pub(super) fn violation_callee(warning: &AuditWarning) -> Option<&str> {
    match &warning.detail {
        AuditWarningDetail::AuditRuleViolation { callee, .. } => Some(callee),
        _ => None,
    }
}

#[test]
fn parses_declarative_call_and_caller_rules() {
    let rules = AuditRules::parse(RULES).expect("rules should parse");
    assert!(
        rules
            .denied_rule("net.minecraft.client.gui.Font", "draw", None)
            .is_some()
    );
    assert!(
        rules
            .denied_rule("net.minecraft.client.gui.GuiGraphics", "drawString", None)
            .is_some()
    );
    assert!(rules.deny_calls.iter().all(|rule| {
        rules
            .denied_rule(&rule.owner, "unrelated", Some(&rule.descriptor))
            .is_none()
    }));
    AuditRules::parse("DENY public Foo x y").unwrap_err();
}

#[test]
fn descriptors_and_permits_match_exact_rules_before_wildcards() {
    let rules = AuditRules::parse(
        r"
            DENY CALL example.Font draw (I)V
            DENY CALL example.Font draw *
            PERMIT CALLER example.Trusted render (I)V
            ",
    )
    .expect("rules should parse");
    assert_eq!(
        rules
            .denied_rule("example.Font", "draw", Some("(I)"))
            .expect("exact descriptor should match")
            .descriptor,
        "(I)V"
    );
    assert_eq!(
        rules
            .denied_rule("example.Font", "draw", Some("(J)"))
            .expect("wildcard descriptor should match")
            .descriptor,
        "*"
    );
    assert!(rules.is_permitted_caller(&Caller {
        owner: "example.Trusted".to_string(),
        member: "render".to_string(),
        descriptor: Some("(I)V".to_string()),
        declaration: "void render(int value)".to_owned(),
        returns_value: false,
    }));
    assert!(!rules.is_permitted_caller(&Caller {
        owner: "example.Trusted".to_string(),
        member: "render".to_string(),
        descriptor: Some("(J)V".to_string()),
        declaration: "void render(long value)".to_owned(),
        returns_value: false,
    }));
}
