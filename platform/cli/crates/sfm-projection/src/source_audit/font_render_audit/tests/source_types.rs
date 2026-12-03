use super::super::audit_rules::AuditRules;
use super::super::java_audit_visitor::audit_java_font_render_surface_with_index;
use super::super::java_source_type_index::JavaSourceTypeIndex;
use super::rules::is_violation;
use crate::source_audit::BranchSourceAuditReport;
use crate::source_audit::SourceLineCount;
use crate::source_audit::source_problem::SourceProblem;

#[test]
fn resolves_cross_source_method_return_types_before_matching_a_rule_member_name() {
    let helper_source = r"
            package example;
            final class SyntaxHelper {
                static CanvasDocumentProjection projectCanvasDocument() {
                    return null;
                }
                record CanvasDocumentProjection(String text) {}
            }
            ";
    let consumer_source = r"
            package example;
            final class Consumer {
                String copyableText() {
                    return SyntaxHelper.projectCanvasDocument().text();
                }
            }
            ";
    let rules = AuditRules::parse("DENY CALL net.minecraft.client.gui.GuiGraphicsExtractor text *")
        .expect("rules should parse");
    let type_index = JavaSourceTypeIndex::build([helper_source, consumer_source])
        .expect("source index should build");
    let mut report = BranchSourceAuditReport::new("1.19.2");

    audit_java_font_render_surface_with_index(
        &mut report,
        "1.19.2",
        "platform/minecraft/src/main/java/example/Consumer.java",
        SourceLineCount::from_text(consumer_source),
        consumer_source,
        &rules,
        &type_index,
    )
    .expect("source should parse");

    assert!(
        report.problems.is_empty(),
        "problems: {:?}",
        report.problems
    );
}

#[test]
fn resolves_list_get_to_the_source_declared_element_type() {
    let canvas_source = r"
            package example;
            import java.util.List;
            final class Canvas {
                List<Glyph> glyphs() {
                    return null;
                }
                record Glyph(String text) {}
            }
            ";
    let consumer_source = r"
            package example;
            final class Consumer {
                String copyableText(Canvas canvas) {
                    return canvas.glyphs().get(0).text();
                }
            }
            ";
    let rules = AuditRules::parse("DENY CALL net.minecraft.client.gui.GuiGraphicsExtractor text *")
        .expect("rules should parse");
    let type_index = JavaSourceTypeIndex::build([canvas_source, consumer_source])
        .expect("source index should build");
    let mut report = BranchSourceAuditReport::new("1.19.2");

    audit_java_font_render_surface_with_index(
        &mut report,
        "1.19.2",
        "platform/minecraft/src/main/java/example/Consumer.java",
        SourceLineCount::from_text(consumer_source),
        consumer_source,
        &rules,
        &type_index,
    )
    .expect("source should parse");

    assert!(
        report.problems.is_empty(),
        "problems: {:?}",
        report.problems
    );
}

#[test]
fn resolves_an_indexed_method_return_to_a_denied_imported_type() {
    let helper_source = r"
            package example;
            import net.minecraft.client.gui.GuiGraphicsExtractor;
            final class Helper {
                static GuiGraphicsExtractor extractor() {
                    return null;
                }
            }
            ";
    let consumer_source = r"
            package example;
            final class Consumer {
                void render() {
                    Helper.extractor().text();
                }
            }
            ";
    let rules = AuditRules::parse("DENY CALL net.minecraft.client.gui.GuiGraphicsExtractor text *")
        .expect("rules should parse");
    let type_index = JavaSourceTypeIndex::build([helper_source, consumer_source])
        .expect("source index should build");
    let mut report = BranchSourceAuditReport::new("1.19.2");

    audit_java_font_render_surface_with_index(
        &mut report,
        "1.19.2",
        "platform/minecraft/src/main/java/example/Consumer.java",
        SourceLineCount::from_text(consumer_source),
        consumer_source,
        &rules,
        &type_index,
    )
    .expect("source should parse");

    let warnings = report
        .problems
        .iter()
        .map(SourceProblem::audit_warning)
        .collect::<Vec<_>>();
    assert_eq!(warnings.len(), 1);
    assert!(is_violation(&warnings[0]));
}
