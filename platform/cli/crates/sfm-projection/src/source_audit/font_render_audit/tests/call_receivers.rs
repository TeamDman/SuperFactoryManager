use super::rules::audit;
use super::rules::is_violation;
use super::rules::violation_callee;
use crate::source_audit::AuditWarningDetail;

#[test]
fn flags_direct_imported_and_var_aliased_font_calls() {
    let warnings = audit(
        r#"
            package example;
            import net.minecraft.client.gui.Font;
            final class Example {
                Font font;
                void render(Font parameter) {
                    Font local = parameter;
                    var alias = this.font;
                    local.draw(null, "a", 0, 0, 0);
                    alias.draw(null, "b", 0, 0, 0);
                }
            }
            "#,
    );
    assert_eq!(warnings.len(), 2);
    assert!(warnings.iter().all(is_violation), "warnings: {warnings:?}");
    assert!(warnings.iter().all(|warning| {
        violation_callee(warning)
            .is_some_and(|callee| callee.contains("net.minecraft.client.gui.Font draw"))
    }));
}

#[test]
fn resolves_var_aliases_from_parameters_qualified_fields_and_this_fields() {
    let warnings = audit(
        r#"
            package example;
            import net.minecraft.client.gui.Font;
            import net.minecraft.client.gui.GuiGraphics;
            final class Holder {
                Font font;
            }
            final class Example {
                Font font;
                void render(GuiGraphics graphics, Holder holder) {
                    var fromGraphics = graphics;
                    var fromHolder = holder.font;
                    var fromThis = this.font;
                    fromGraphics.drawString(null, "graphics", 0, 0, 0);
                    fromHolder.draw(null, "holder", 0, 0, 0);
                    fromThis.draw(null, "this", 0, 0, 0);
                }
            }
            "#,
    );
    assert_eq!(warnings.len(), 3);
    assert!(warnings.iter().all(is_violation), "warnings: {warnings:?}");
}

#[test]
fn local_shadowing_prevents_a_field_type_from_leaking_into_the_call() {
    let warnings = audit(
        r#"
            package example;
            import net.minecraft.client.gui.Font;
            final class Example {
                Font target;
                void render(Other target) {
                    target.draw(null, "not a font", 0, 0, 0);
                }
            }
            "#,
    );
    assert_eq!(warnings.len(), 0);
}

#[test]
fn flags_gui_graphics_but_ignores_an_unrelated_method_name() {
    let warnings = audit(
        r#"
            package example;
            import net.minecraft.client.gui.GuiGraphics;
            final class Example {
                void render(GuiGraphics graphics, Other other) {
                    graphics.drawString(null, "a", 0, 0, 0);
                    other.drawString();
                }
            }
            "#,
    );
    assert_eq!(warnings.len(), 1);
    assert!(
        violation_callee(&warnings[0])
            .is_some_and(|callee| callee.contains("GuiGraphics drawString"))
    );
}

#[test]
fn resolves_implicit_screen_text_calls_as_definite_violations() {
    let warnings = audit(
        r#"
            package example;
            import net.minecraft.client.gui.screens.Screen;
            final class Example extends Screen {
                void render() {
                    drawString(null, null, "caption", 0, 0, 0);
                    this.drawString(null, null, "caption", 0, 0, 0);
                    super.drawString(null, null, "caption", 0, 0, 0);
                    drawCenteredString(null, null, "caption", 0, 0, 0);
                }
            }
            "#,
    );
    assert_eq!(warnings.len(), 4, "warnings: {warnings:?}");
    assert!(warnings.iter().all(|warning| {
        is_violation(warning)
            && violation_callee(warning)
                .is_some_and(|callee| callee.contains("net.minecraft.client.gui.screens.Screen"))
    }));
}

#[test]
fn does_not_mistake_a_declared_text_helper_for_the_screen_inherited_helper() {
    let warnings = audit(
        r#"
            package example;
            import net.minecraft.client.gui.screens.Screen;
            final class Example extends Screen {
                void drawString(String text) {}
                void render() { drawString("local helper"); }
            }
            "#,
    );
    assert!(warnings.is_empty(), "warnings: {warnings:?}");
}

#[test]
fn allows_only_the_permitted_caller_context() {
    let warnings = audit(
        r#"
            package ca.teamdman.sfm.client.screen;
            import net.minecraft.client.gui.Font;
            final class SFMFontUtils {
                Object minecraft;
                static void draw(Font font) {
                    font.draw(null, "a", 0, 0, 0);
                }
                void drawThroughUnresolvedFieldAccess() {
                    minecraft.font.draw(null, "b", 0, 0, 0);
                }
            }
            "#,
    );
    assert_eq!(warnings.len(), 0);
}

#[test]
fn caller_signatures_are_normalized_for_java_diagnostic_frames() {
    let warnings = audit(
        r#"
            package example;
            import net.minecraft.client.gui.Font;
            final class Example {
                Font font;
                public String copyableText( int spaceWidth, int lineHeight ) {
                    return font.draw(null, "a", 0, 0, 0);
                }
            }
            "#,
    );

    assert!(matches!(
        &warnings[0].detail,
        AuditWarningDetail::AuditRuleViolation { call_site, .. }
            if call_site.method_declaration
                == "public String copyableText(int spaceWidth, int lineHeight)"
    ));
}
