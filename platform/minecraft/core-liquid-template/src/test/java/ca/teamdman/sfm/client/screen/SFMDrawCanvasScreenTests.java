{% project_file_if features.dev_core %}
package ca.teamdman.sfm.client.screen;

{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.context.SFMContextTextCoordinates;
import ca.teamdman.sfm.client.text_editor.SFMTextDocumentRange;
import ca.teamdman.sfm.client.text_editor.SFMTextDocumentSelection;
{% endif %}
{% endcase %}
import org.junit.jupiter.api.Test;

import java.util.HashSet;
import java.util.List;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_explorer_editor %}
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;
{% endif %}
{% endcase %}
{% if features.dev_119 %}
import net.minecraft.SharedConstants;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.server.Bootstrap;
import org.lwjgl.glfw.GLFW;

import static org.junit.jupiter.api.Assertions.assertFalse;
{% endif %}

public class SFMDrawCanvasScreenTests {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_explorer_editor %}
    @Test
    public void keyboardExtensionKeepsExactAnchorAcrossDirectionChangesAndCollapsesWithoutShift() {
        String text = "α💡\r\nsecond\r\n";
        var start = SFMContextTextCoordinates.atLineColumn(text, 0, 1);
        var end = SFMContextTextCoordinates.atLineColumn(text, 1, 3);
        var before = SFMContextTextCoordinates.atLineColumn(text, 0, 0);
        var initial = new SFMTextDocumentSelection("pointer-primary", start, start, true);
        var forward = SFMDrawCanvasScreen.selectionAfterNavigation(initial, end, true);
        forward.validateAgainst(text);
        assertEquals(start, forward.anchor());
        assertEquals(end, forward.active());
        var backward = SFMDrawCanvasScreen.selectionAfterNavigation(forward, before, true);
        backward.validateAgainst(text);
        assertEquals(start, backward.anchor());
        assertEquals(before, backward.orderedRange().start());
        var collapsed = SFMDrawCanvasScreen.selectionAfterNavigation(backward, end, false);
        collapsed.validateAgainst(text);
        assertTrue(collapsed.collapsed());
        assertEquals(end, collapsed.anchor());
    }

    @Test
    public void readOnlySelectAllIsOneExactRangeIncludingCrLfUnicodeAndTerminalNewline() {
        for (String text : List.of("", "α💡\r\nsecond\r\n", "source line\n".repeat(3000))) {
            var selection = SFMDrawCanvasScreen.entireDocumentSelection(text);
            selection.validateAgainst(text);
            assertEquals(0, selection.anchor().byteOffset());
            assertEquals(text.getBytes(java.nio.charset.StandardCharsets.UTF_8).length,
                    selection.active().byteOffset());
            assertTrue(selection.primary());
        }
    }

    @Test
    public void highlightCacheReusesRowsButRevalidatesEveryChangedDocument() {
        var cache = new SFMDrawCanvasScreen.TextHighlightCache();
        String text = "α💡\r\nsecond\r\n";
        var range = new SFMTextDocumentRange(
                SFMContextTextCoordinates.atLineColumn(text, 0, 0),
                SFMContextTextCoordinates.atLineColumn(text, 1, 6));
        var expected = SFMDrawCanvasScreen.textHighlightRows(text, range);
        for (int frame = 0; frame < 100; frame++) {
            assertEquals(expected, cache.rows(new String(text), range));
        }
        assertEquals(1, cache.projectionCount());
        assertThrows(IllegalArgumentException.class, () -> cache.rows("short", range));
        assertEquals(0, cache.cachedRangeCount());
        assertEquals(expected, cache.rows(text, range));
        assertEquals(3, cache.projectionCount());
    }

    @Test
    public void highlightCacheDoesNotRetainUnboundedCopiesOfLongLines() {
        var cache = new SFMDrawCanvasScreen.TextHighlightCache();
        String text = "x".repeat(1_048_577);
        var range = new SFMTextDocumentRange(
                SFMContextTextCoordinates.atLineColumn(text, 0, 0),
                SFMContextTextCoordinates.atLineColumn(text, 0, 1));
        assertEquals(1, cache.rows(text, range).size());
        assertEquals(0, cache.cachedRangeCount());
    }

    @Test
    public void wholeSourceCommentRequiresExactTextIncludingTerminalNewline() {
        String exact = "{\r\n  \"name\": \"😀\"\r\n}\r\n";
        var selection = SFMDrawCanvasScreen.entireDocumentSelection(exact);
        var range = new SFMTextDocumentRange(selection.anchor(), selection.active());
        var cache = new SFMDrawCanvasScreen.TextHighlightCache();
        assertEquals(3, cache.rows(exact, range).size());
        assertThrows(IllegalArgumentException.class,
                () -> cache.rows(exact.replace("\r\n", "\n").stripTrailing(), range));
        assertEquals(3, cache.rows(exact, range).size());
    }

    @Test
    public void projectedLfHoverCoordinatesMapToExactCrlfBaselineWithoutAddressingItsInterior() {
        String projected = "first\nsecond\nemoji \uD83D\uDE80 target";
        String baseline = "first\r\nsecond\r\nemoji \uD83D\uDE80 target";

        assertEquals(
                SFMContextTextCoordinates.atLineColumn(baseline, 1, 0),
                SFMDrawCanvasScreen.contextPositionAtProjectedUtf16Offset(
                        projected,
                        baseline,
                        projected.indexOf("second")
                ).orElseThrow()
        );
        assertEquals(
                SFMContextTextCoordinates.atLineColumn(baseline, 2, 8),
                SFMDrawCanvasScreen.contextPositionAtProjectedUtf16Offset(
                        projected,
                        baseline,
                        projected.indexOf("target")
                ).orElseThrow()
        );
    }

    @Test
    public void incompatibleProjectedCoordinateIsReportedAsAbsentInsteadOfCrashingInputHandling() {
        assertTrue(SFMDrawCanvasScreen.contextPositionAtProjectedUtf16Offset(
                "first\nsecond",
                "first",
                "first\nsecond".indexOf("second")
        ).isEmpty());
    }

    @Test
    public void canvasTerminalRowSelectionRebasesToImmutableBaselineEof() {
        String canvas = "structured diff\n";
        String baseline = "structured diff";
        var canvasEof = SFMContextTextCoordinates.atUtf16Offset(canvas, canvas.length());
        SFMTextDocumentSelection selection = new SFMTextDocumentSelection(
                "selection-0", canvasEof, canvasEof, true);

        SFMTextDocumentSelection rebased = SFMDrawCanvasScreen.rebaseSelection(
                canvas, baseline, selection).orElseThrow();

        var baselineEof = SFMContextTextCoordinates.atUtf16Offset(baseline, baseline.length());
        assertEquals(baselineEof, rebased.anchor());
        assertEquals(baselineEof, rebased.active());
    }

    @Test
    public void canvasSelectionRebasesCrLfByLogicalLineAndUnicodeColumn() {
        String canvas = "first\nemoji 💡 value";
        String baseline = "first\r\nemoji 💡 value";
        var canvasStart = SFMContextTextCoordinates.atLineColumn(canvas, 1, 6);
        var canvasEnd = SFMContextTextCoordinates.atLineColumn(canvas, 1, 7);
        SFMTextDocumentSelection selection = new SFMTextDocumentSelection(
                "selection-0", canvasStart, canvasEnd, true);

        SFMTextDocumentSelection rebased = SFMDrawCanvasScreen.rebaseSelection(
                canvas, baseline, selection).orElseThrow();

        assertEquals(SFMContextTextCoordinates.atLineColumn(baseline, 1, 6), rebased.anchor());
        assertEquals(SFMContextTextCoordinates.atLineColumn(baseline, 1, 7), rebased.active());
    }

    @Test
    public void incompatibleNonEofSelectionIsOmittedInsteadOfClipped() {
        String canvas = "first\nsecond";
        String baseline = "first";
        var second = SFMContextTextCoordinates.atLineColumn(canvas, 1, 0);
        SFMTextDocumentSelection selection = new SFMTextDocumentSelection(
                "selection-0", second, second, true);

        assertTrue(SFMDrawCanvasScreen.rebaseSelection(canvas, baseline, selection).isEmpty());
    }

    @Test
    public void exactHighlightPreservesValidHalfOpenEofAfterTrailingNewline() {
        String source = "first\nsecond\n";
        SFMTextDocumentRange range = new SFMTextDocumentRange(
                SFMContextTextCoordinates.atLineColumn(source, 1, 0),
                SFMContextTextCoordinates.atLineColumn(source, 2, 0)
        );

        assertEquals(
                List.of(new SFMDrawCanvasScreen.TextHighlightRow(1, "second", 0, "second".length())),
                SFMDrawCanvasScreen.textHighlightRows(source, range)
        );
    }

    @Test
    public void exactHighlightPreservesFullFileRangeForCrLfUnicodeAndLeadingEmptyLine() {
        String source = "\r\nα💡\r\n";
        SFMTextDocumentRange range = new SFMTextDocumentRange(
                SFMContextTextCoordinates.atLineColumn(source, 0, 0),
                SFMContextTextCoordinates.atLineColumn(source, 2, 0)
        );

        assertEquals(
                List.of(new SFMDrawCanvasScreen.TextHighlightRow(1, "α💡", 0, "α💡".length())),
                SFMDrawCanvasScreen.textHighlightRows(source, range)
        );
    }

    @Test
    public void exactHighlightDoesNotPaintMultipleEmptyLinesAtEof() {
        String source = "body\n\n";
        SFMTextDocumentRange range = new SFMTextDocumentRange(
                SFMContextTextCoordinates.atLineColumn(source, 0, 0),
                SFMContextTextCoordinates.atLineColumn(source, 2, 0)
        );

        assertEquals(
                List.of(new SFMDrawCanvasScreen.TextHighlightRow(0, "body", 0, "body".length())),
                SFMDrawCanvasScreen.textHighlightRows(source, range)
        );
    }

    @Test
    public void exactHighlightPreservesFullFileRangeEndingOnLineOneHundredNinety() {
        String source = "line\n".repeat(190);
        SFMTextDocumentRange range = new SFMTextDocumentRange(
                SFMContextTextCoordinates.atLineColumn(source, 0, 0),
                SFMContextTextCoordinates.atLineColumn(source, 190, 0)
        );

        List<SFMDrawCanvasScreen.TextHighlightRow> rows = SFMDrawCanvasScreen.textHighlightRows(source, range);
        assertEquals(190, rows.size());
        assertEquals(189, rows.get(rows.size() - 1).line());
    }

    @Test
    public void exactHighlightRejectsRangeAfterDocumentWasShortened() {
        String original = "first\nsecond\n";
        SFMTextDocumentRange range = new SFMTextDocumentRange(
                SFMContextTextCoordinates.atLineColumn(original, 1, 0),
                SFMContextTextCoordinates.atLineColumn(original, 2, 0)
        );

        assertThrows(
                IllegalArgumentException.class,
                () -> SFMDrawCanvasScreen.textHighlightRows("first", range)
        );
    }

{% endif %}
    @Test
    public void resizingViewportKeepsCanvasOriginAtSameScreenOffset() {
        double initialCamera = 427.0D / 2.0D - 32.0D;
        double resizedCamera = SFMDrawCanvasScreen.resizeCameraAxis(
                initialCamera,
                1.0D,
                427,
                103
        );

        assertEquals(32.0D, -initialCamera + 427.0D / 2.0D);
        assertEquals(32.0D, -resizedCamera + 103.0D / 2.0D);
    }

{% endcase %}
    @Test
    public void unionRectsMergesOverlappingRectangles() {
        assertEquals(
                Set.of(new SFMDrawCanvasScreen.CanvasRect(0, 0, 15, 10)),
                new HashSet<>(SFMDrawCanvasScreen.unionRects(List.of(
                        new SFMDrawCanvasScreen.CanvasRect(0, 0, 10, 10),
                        new SFMDrawCanvasScreen.CanvasRect(5, 0, 15, 10)
                )))
        );
    }

    @Test
    public void unionRectsKeepsSeparateRectanglesSeparate() {
        assertEquals(
                Set.of(
                        new SFMDrawCanvasScreen.CanvasRect(0, 0, 10, 10),
                        new SFMDrawCanvasScreen.CanvasRect(20, 0, 30, 10)
                ),
                new HashSet<>(SFMDrawCanvasScreen.unionRects(List.of(
                        new SFMDrawCanvasScreen.CanvasRect(0, 0, 10, 10),
                        new SFMDrawCanvasScreen.CanvasRect(20, 0, 30, 10)
                )))
        );
    }

    @Test
    public void unionRectsPreservesLShapedSelectionMask() {
        assertEquals(
                Set.of(
                        new SFMDrawCanvasScreen.CanvasRect(0, 0, 10, 10),
                        new SFMDrawCanvasScreen.CanvasRect(0, 10, 20, 20)
                ),
                new HashSet<>(SFMDrawCanvasScreen.unionRects(List.of(
                        new SFMDrawCanvasScreen.CanvasRect(0, 0, 10, 10),
                        new SFMDrawCanvasScreen.CanvasRect(0, 10, 10, 20),
                        new SFMDrawCanvasScreen.CanvasRect(10, 10, 20, 20)
                )))
        );
    }

    @Test
    public void unionRectsDoesNotOverlapAroundPartialIntersection() {
        assertEquals(
                Set.of(
                        new SFMDrawCanvasScreen.CanvasRect(0, 0, 10, 5),
                        new SFMDrawCanvasScreen.CanvasRect(0, 5, 15, 10),
                        new SFMDrawCanvasScreen.CanvasRect(5, 10, 15, 15)
                ),
                new HashSet<>(SFMDrawCanvasScreen.unionRects(List.of(
                        new SFMDrawCanvasScreen.CanvasRect(0, 0, 10, 10),
                        new SFMDrawCanvasScreen.CanvasRect(5, 5, 15, 15)
                )))
        );
    }
{% if features.dev_119 %}

    @Test
    public void canvasScrollZoomRegionExcludesBottomToolbarAndOutOfBounds() {
        assertTrue(SFMDrawCanvasScreen.isCanvasScrollZoomRegion(0, 0, 320, 180));
        assertTrue(SFMDrawCanvasScreen.isCanvasScrollZoomRegion(160, 151, 320, 180));
        assertEquals(false, SFMDrawCanvasScreen.isCanvasScrollZoomRegion(160, 152, 320, 180));
        assertEquals(false, SFMDrawCanvasScreen.isCanvasScrollZoomRegion(160, 170, 320, 180));
        assertEquals(false, SFMDrawCanvasScreen.isCanvasScrollZoomRegion(-1, 40, 320, 180));
        assertEquals(false, SFMDrawCanvasScreen.isCanvasScrollZoomRegion(320, 40, 320, 180));
    }

    @Test
    public void blankGlyphTextOnlyAcceptsWhitespace() {
        assertTrue(SFMDrawCanvasScreen.isBlankGlyphText(null));
        assertTrue(SFMDrawCanvasScreen.isBlankGlyphText(""));
        assertTrue(SFMDrawCanvasScreen.isBlankGlyphText(" \t\r\n\u2003"));
        assertFalse(SFMDrawCanvasScreen.isBlankGlyphText("a"));
        assertFalse(SFMDrawCanvasScreen.isBlankGlyphText(" a "));
    }

    @Test
    public void textObjectHitRequiresANonWhitespaceGlyph() {
        SFMDrawCanvasModel model = new SFMDrawCanvasModel();
        model.replaceGlyphs(List.of(
                new SFMDrawCanvasModel.CanvasGlyph("a", 0, 0, 6),
                new SFMDrawCanvasModel.CanvasGlyph(" ", 6, 0, 6),
                new SFMDrawCanvasModel.CanvasGlyph("b", 12, 0, 6)
        ));
        SFMDrawCanvasDocumentIndex index = model.documentIndex(6, 9);
        assertTrue(SFMDrawCanvasScreen.hasTextObjectAtCanvas(index, 2, 2));
        assertFalse(SFMDrawCanvasScreen.hasTextObjectAtCanvas(index, 8, 2));
        assertTrue(SFMDrawCanvasScreen.hasTextObjectAtCanvas(index, 14, 2));
        assertFalse(SFMDrawCanvasScreen.hasTextObjectAtCanvas(index, 40, 2));
        assertFalse(SFMDrawCanvasScreen.hasTextObjectAtCanvas(index, 2, 40));
    }

    @Test
    public void plainWheelScrollsVerticallyWithoutZooming() throws Exception {
        SFMDrawCanvasScreen canvas = canvasForPointerTests();
        setDoubleField(canvas, "zoom", 2.0D);
        setDoubleField(canvas, "cameraX", 100.0D);
        setDoubleField(canvas, "cameraY", 200.0D);
        assertTrue(scroll(canvas, 160.0D, 90.0D, 1.0D, 0));
        assertEquals(100.0D, doubleField(canvas, "cameraX"), 1.0E-9D);
        assertEquals(182.0D, doubleField(canvas, "cameraY"), 1.0E-9D);
        assertEquals(2.0D, doubleField(canvas, "zoom"), 1.0E-9D);
    }

    @Test
    public void shiftWheelScrollsHorizontallyWithoutVerticalMovementOrZoom() throws Exception {
        SFMDrawCanvasScreen canvas = canvasForPointerTests();
        setDoubleField(canvas, "zoom", 2.0D);
        setDoubleField(canvas, "cameraX", 100.0D);
        setDoubleField(canvas, "cameraY", 200.0D);
        assertTrue(scroll(canvas, 160.0D, 90.0D, 1.0D, GLFW.GLFW_MOD_SHIFT));
        assertEquals(82.0D, doubleField(canvas, "cameraX"), 1.0E-9D);
        assertEquals(200.0D, doubleField(canvas, "cameraY"), 1.0E-9D);
        assertEquals(2.0D, doubleField(canvas, "zoom"), 1.0E-9D);
    }

    @Test
    public void controlWheelZoomsAroundThePointer() throws Exception {
        SFMDrawCanvasScreen canvas = canvasForPointerTests();
        setDoubleField(canvas, "zoom", 1.0D);
        setDoubleField(canvas, "cameraX", 10.0D);
        setDoubleField(canvas, "cameraY", 20.0D);
        assertTrue(scroll(canvas, 160.0D, 90.0D, 1.0D, GLFW.GLFW_MOD_CONTROL));
        double zoom = doubleField(canvas, "zoom");
        assertTrue(zoom > 1.0D);
        assertEquals(10.0D, (160.0D - canvas.width / 2.0D) / zoom + doubleField(canvas, "cameraX"), 1.0E-9D);
        assertEquals(20.0D, (90.0D - canvas.height / 2.0D) / zoom + doubleField(canvas, "cameraY"), 1.0E-9D);
    }

    @Test
    public void wheelWhilePanningZoomsAndResyncsTheDragAnchor() throws Exception {
        SFMDrawCanvasScreen canvas = canvasForPointerTests();
        setDoubleField(canvas, "zoom", 1.0D);
        setDoubleField(canvas, "cameraX", 10.0D);
        setDoubleField(canvas, "cameraY", 20.0D);
        assertTrue(canvas.mouseClicked(160.0D, 90.0D, GLFW.GLFW_MOUSE_BUTTON_MIDDLE));
        assertTrue(booleanField(canvas, "panning"));
        assertEquals(GLFW.GLFW_MOUSE_BUTTON_MIDDLE, intField(canvas, "activePanButton"));

        double beforeZoom = doubleField(canvas, "zoom");
        assertTrue(scroll(canvas, 160.0D, 90.0D, 1.0D, 0));
        double afterZoom = doubleField(canvas, "zoom");
        assertTrue(afterZoom > beforeZoom);
        assertEquals(160.0D, doubleField(canvas, "panAnchorMouseX"), 1.0E-9D);
        assertEquals(90.0D, doubleField(canvas, "panAnchorMouseY"), 1.0E-9D);
        assertEquals(doubleField(canvas, "cameraX"), doubleField(canvas, "panAnchorCameraX"), 1.0E-9D);
        assertEquals(doubleField(canvas, "cameraY"), doubleField(canvas, "panAnchorCameraY"), 1.0E-9D);

        double cameraX = doubleField(canvas, "cameraX");
        double cameraY = doubleField(canvas, "cameraY");
        assertTrue(canvas.mouseDragged(160.0D, 90.0D, GLFW.GLFW_MOUSE_BUTTON_MIDDLE, 0.0D, 0.0D));
        assertEquals(cameraX, doubleField(canvas, "cameraX"), 1.0E-9D);
        assertEquals(cameraY, doubleField(canvas, "cameraY"), 1.0E-9D);

        assertTrue(canvas.mouseDragged(172.0D, 98.0D, GLFW.GLFW_MOUSE_BUTTON_MIDDLE, 12.0D, 8.0D));
        assertEquals(cameraX - 12.0D / afterZoom, doubleField(canvas, "cameraX"), 1.0E-9D);
        assertEquals(cameraY - 8.0D / afterZoom, doubleField(canvas, "cameraY"), 1.0E-9D);
        assertTrue(canvas.mouseReleased(172.0D, 98.0D, GLFW.GLFW_MOUSE_BUTTON_MIDDLE));
        assertFalse(booleanField(canvas, "panning"));
        assertEquals(-1, intField(canvas, "activePanButton"));
    }

    @Test
    public void middleAndRightButtonsPanTheCanvasButRightOnToolbarDoesNot() throws Exception {
        SFMDrawCanvasScreen canvas = canvasForPointerTests();
        assertTrue(canvas.mouseClicked(160.0D, 90.0D, GLFW.GLFW_MOUSE_BUTTON_RIGHT));
        assertTrue(booleanField(canvas, "panning"));
        assertEquals(GLFW.GLFW_MOUSE_BUTTON_RIGHT, intField(canvas, "activePanButton"));
        assertTrue(canvas.mouseReleased(160.0D, 90.0D, GLFW.GLFW_MOUSE_BUTTON_RIGHT));
        assertFalse(booleanField(canvas, "panning"));

        assertTrue(canvas.mouseClicked(160.0D, 90.0D, GLFW.GLFW_MOUSE_BUTTON_MIDDLE));
        assertTrue(booleanField(canvas, "panning"));
        assertEquals(GLFW.GLFW_MOUSE_BUTTON_MIDDLE, intField(canvas, "activePanButton"));
        assertTrue(canvas.mouseReleased(160.0D, 90.0D, GLFW.GLFW_MOUSE_BUTTON_MIDDLE));
        assertFalse(booleanField(canvas, "panning"));

        canvas.mouseClicked(160.0D, canvas.height - 10.0D, GLFW.GLFW_MOUSE_BUTTON_RIGHT);
        assertFalse(booleanField(canvas, "panning"));
    }

    private static boolean scroll(SFMDrawCanvasScreen canvas, double mouseX, double mouseY, double delta, int modifiers) {
        return ca.teamdman.sfm.client.input.SFMPointerInputModifiers.during(
                modifiers, () -> canvas.mouseScrolled(mouseX, mouseY, delta));
    }

    private static SFMDrawCanvasScreen canvasForPointerTests() {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        SFMDrawCanvasScreen canvas = new SFMDrawCanvasScreen((Screen) null);
        canvas.width = 320;
        canvas.height = 180;
        return canvas;
    }

    private static double doubleField(Object target, String name) throws Exception {
        var field = target.getClass().getDeclaredField(name);
        field.setAccessible(true);
        return field.getDouble(target);
    }

    private static int intField(Object target, String name) throws Exception {
        var field = target.getClass().getDeclaredField(name);
        field.setAccessible(true);
        return field.getInt(target);
    }

    private static boolean booleanField(Object target, String name) throws Exception {
        var field = target.getClass().getDeclaredField(name);
        field.setAccessible(true);
        return field.getBoolean(target);
    }

    private static void setDoubleField(Object target, String name, double value) throws Exception {
        var field = target.getClass().getDeclaredField(name);
        field.setAccessible(true);
        field.setDouble(target, value);
    }
{% endif %}
}
