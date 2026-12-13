{% project_file_if features.dev_core %}
package ca.teamdman.sfm.client.screen;

import ca.teamdman.sfm.SFM;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.context.SFMContextCursorProjection;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.context.SFMContextDocumentProjection;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.context.SFMContextPosition;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.context.SFMContextTextCoordinates;
{% endif %}
{% else %}
{% endif %}
{% endcase %}
import ca.teamdman.sfm.client.screen.widget.SFMButtonBuilder;
import ca.teamdman.sfm.client.screen.text_editor.ISFMTextEditScreen;
{% if features.dev_core %}
import ca.teamdman.sfm.client.screen.text_editor.SFMDocumentActionTarget;
{% endif %}
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor and features.dev_119 %}
import ca.teamdman.sfm.client.screen.text_editor.SFMTextEditorPointerSelection;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.semantic.SFMNavigationFramingPolicy;
{% endif %}
{% if features.dev_119 and features.dev_explorer_editor %}
import ca.teamdman.sfm.client.semantic.SFMJavaCanvasInteractionRegions;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.semantic.SFMSpatialSemanticContract;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.syntax.SFMSyntaxHighlightResult;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.syntax.SFMSyntaxHighlightRuntime;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.syntax.SFMTextEditorSyntaxSession;
{% endif %}
{% if features.dev_119 and features.dev_explorer_editor %}
import ca.teamdman.sfm.client.symbol.SFMSymbolHoverIdentity;
{% endif %}
{% if features.dev_119 and features.dev_explorer_editor %}
import ca.teamdman.sfm.client.symbol.SFMJavaInteractionMap;
{% endif %}
{% else %}
{% endif %}
{% endcase %}
import ca.teamdman.sfm.client.text_editor.ISFMTextEditScreenOpenContext;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.text_editor.SFMExactDocumentSelectionPublication;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.text_editor.SFMTextDocumentSaveResult;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.text_editor.SFMTextDocumentDecoration;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.text_editor.SFMTextDocumentLanguage;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.text_editor.SFMTextDocumentSnapshot;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.text_editor.SFMTextDocumentPosition;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.text_editor.SFMTextDocumentRange;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.text_editor.SFMTextDocumentSelection;
{% endif %}
{% else %}
{% endif %}
{% endcase %}
import ca.teamdman.sfm.common.config.SFMConfig;
import ca.teamdman.sfm.common.localization.LocalizationEntry;
import ca.teamdman.sfm.common.localization.SFMLocalizationDatagen;
{% case minecraft_version %}
{% when "1.19.4" %}
import ca.teamdman.sfm.common.util.MCVersionDependentBehaviour;
import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.Tesselator;
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
import ca.teamdman.sfm.common.util.MCVersionDependentBehaviour;
import net.minecraft.client.gui.GuiGraphics;
{% when "26.1.2" %}
import ca.teamdman.sfm.common.util.MCVersionDependentBehaviour;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.input.CharacterEvent;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
{% when "1.19.2" %}
import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.Tesselator;
{% endcase %}
import net.minecraft.client.Minecraft;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% when "1.19.2", "1.19.4" %}
import net.minecraft.client.gui.GuiComponent;
{% endcase %}
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.screens.ConfirmScreen;
import net.minecraft.client.gui.screens.Screen;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% when "1.19.2", "1.19.4" %}
import net.minecraft.client.renderer.MultiBufferSource;
{% endcase %}
import net.minecraft.ChatFormatting;
import net.minecraft.network.chat.CommonComponents;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MutableComponent;
{% case minecraft_version %}
{% when "26.1.2" %}
import net.minecraft.resources.Identifier;
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
import net.minecraft.resources.ResourceLocation;
{% endcase %}
import net.minecraft.server.packs.resources.Resource;
import net.minecraft.util.Mth;
import org.lwjgl.glfw.GLFW;

{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% else %}
import java.io.BufferedReader;
import java.io.IOException;
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
import java.io.BufferedReader;
import java.io.IOException;
{% endcase %}
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
import java.util.Objects;
import java.util.Optional;
import java.io.BufferedReader;
import java.io.IOException;
import java.util.Set;
import java.util.concurrent.atomic.AtomicLong;
{% else %}
{% endif %}
{% endcase %}
import java.util.stream.Collectors;

{% if features.dev_core %}
public class SFMDrawCanvasScreen extends Screen implements ISFMTextEditScreen, SFMDocumentActionTarget {
{% else %}
public class SFMDrawCanvasScreen extends Screen implements ISFMTextEditScreen {
{% endif %}
    @SFMLocalizationDatagen
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
    public static final LocalizationEntry DRAW_CANVAS_READ_ONLY_DOCUMENT = new LocalizationEntry(
            "gui.sfm.draw_canvas.read_only",
            "Read-only document"
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    public static final LocalizationEntry TEXT_EDITOR_V3_READ_ONLY_DOCUMENT = new LocalizationEntry(
            "gui.sfm.text_editor_v3.read_only",
            "Read-only"
{% else %}
    public static final LocalizationEntry DRAW_CANVAS_READ_ONLY_DOCUMENT = new LocalizationEntry(
            "gui.sfm.draw_canvas.read_only",
            "Read-only document"
{% endif %}
{% endcase %}
    );
    @SFMLocalizationDatagen
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
    public static final LocalizationEntry DRAW_CANVAS_SFML_BUTTON_TOOLTIP_PREFIX = new LocalizationEntry(
            "gui.sfm.draw_canvas.sfml_button.tooltip.prefix",
            "Drag onto the canvas to insert "
    );
    @SFMLocalizationDatagen
    public static final LocalizationEntry DRAW_CANVAS_DONE_BUTTON_TOOLTIP_PREFIX = new LocalizationEntry(
            "gui.sfm.draw_canvas.done_button.tooltip.prefix",
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    public static final LocalizationEntry TEXT_EDITOR_V3_DONE_BUTTON_TOOLTIP_PREFIX = new LocalizationEntry(
            "gui.sfm.text_editor_v3.done_button.tooltip.prefix",
{% else %}
    public static final LocalizationEntry DRAW_CANVAS_SFML_BUTTON_TOOLTIP_PREFIX = new LocalizationEntry(
            "gui.sfm.draw_canvas.sfml_button.tooltip.prefix",
            "Drag onto the canvas to insert "
    );
    @SFMLocalizationDatagen
    public static final LocalizationEntry DRAW_CANVAS_DONE_BUTTON_TOOLTIP_PREFIX = new LocalizationEntry(
            "gui.sfm.draw_canvas.done_button.tooltip.prefix",
{% endif %}
{% endcase %}
            "Press "
    );
    @SFMLocalizationDatagen
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
    public static final LocalizationEntry DRAW_CANVAS_DONE_BUTTON_TOOLTIP_SUFFIX = new LocalizationEntry(
            "gui.sfm.draw_canvas.done_button.tooltip.suffix",
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    public static final LocalizationEntry TEXT_EDITOR_V3_DONE_BUTTON_TOOLTIP_SUFFIX = new LocalizationEntry(
            "gui.sfm.text_editor_v3.done_button.tooltip.suffix",
{% else %}
    public static final LocalizationEntry DRAW_CANVAS_DONE_BUTTON_TOOLTIP_SUFFIX = new LocalizationEntry(
            "gui.sfm.draw_canvas.done_button.tooltip.suffix",
{% endif %}
{% endcase %}
            " to save"
    );
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    @SFMLocalizationDatagen
    public static final LocalizationEntry TEXT_EDITOR_V3_COPIED_SELECTION = new LocalizationEntry(
            "gui.sfm.text_editor_v3.copied_selection",
            "Copied selection to clipboard"
    );
{% else %}
{% endif %}
{% endcase %}

    private static final int BACKGROUND = 0xFF15191E;
    private static final int MINOR_GRID = 0xFF252C34;
    private static final int MAJOR_GRID = 0xFF343D47;
    private static final int AXIS_X = 0xFF9A6B6B;
    private static final int AXIS_Y = 0xFF6D9075;
    private static final int CURSOR_TRAIL = 0xFFFF8A8A;
    private static final int GLYPH = 0xFFE6EDF3;
    private static final int GLYPH_BOUNDS = 0xFFFF5CCD;
    private static final int HUD_BACKGROUND = 0xC0181D23;
    private static final int HUD_BORDER = 0xFF4B5563;
    private static final int HUD_TEXT = 0xFFE6EDF3;
    private static final int HUD_MUTED = 0xFF9CA3AF;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    private static final int READ_ONLY_CHROME_BACKGROUND = 0xFF181D23;
{% else %}
{% endif %}
{% endcase %}
    private static final int INPUT_LOG_LIMIT = 8;
    private static final double MIN_ZOOM = 0.05D;
    private static final double MAX_ZOOM = 8.0D;
    private static final double ZOOM_STEP = 1.15D;
    private static final double BASE_GRID_STEP = 32.0D;
    private static final double MAJOR_GRID_INTERVAL = 5.0D;
    private static final double MIN_GRID_PIXEL_STEP = 12.0D;
    private static final int CURSOR_TRAIL_LIMIT = 48;
    private static final double CURSOR_TRAIL_MIN_DISTANCE = 2.0D;
    private static final int DEFAULT_ORIGIN_MARGIN = 32;
    private static final double KEYBOARD_PAN_SCREEN_PIXELS = 64.0D;
    private static final int FIT_CONTENT_MARGIN = 32;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    private static final AtomicLong NEXT_SYNTAX_ORIGIN = new AtomicLong();
{% else %}
{% endif %}
{% endcase %}
    private static final int FOCUS_BORDER = 0xFF60A5FA;
    private static final int PANEL_BACKGROUND = 0xF01A2028;
    private static final int PANEL_TAB_BACKGROUND = 0xF0283340;
    private static final int EMBEDDED_DOCUMENT_BACKGROUND = 0xE81A2028;
    private static final int EMBEDDED_DOCUMENT_BORDER = 0xFF7C8A9B;
    private static final int EMBEDDED_DOCUMENT_HANDLE = 0xFFE6EDF3;
    private static final int INSERT_DRAG_LINE = 0xFF60A5FA;
{% case minecraft_version %}
{% when "26.1.2" %}
    private static final Identifier SFML_GRAMMAR_RESOURCE = sfmlGrammarResource();

    @MCVersionDependentBehaviour
    private static Identifier sfmlGrammarResource() {
        return Identifier.fromNamespaceAndPath(SFM.MOD_ID, "grammar/sfml/sfml.g4");
    }
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4" %}
    private static final ResourceLocation SFML_GRAMMAR_RESOURCE = new ResourceLocation(SFM.MOD_ID, "grammar/sfml/sfml.g4");
{% when "1.21", "1.21.1" %}
    private static final ResourceLocation SFML_GRAMMAR_RESOURCE = sfmlGrammarResource();

    @MCVersionDependentBehaviour
    private static ResourceLocation sfmlGrammarResource() {
        return ResourceLocation.fromNamespaceAndPath(SFM.MOD_ID, "grammar/sfml/sfml.g4");
    }
{% endcase %}

    private final Screen previousScreen;
    private final ISFMTextEditScreenOpenContext openContext;
    private final boolean pushed;
    private SFMDrawCanvasModel model = new SFMDrawCanvasModel();
    private final List<CanvasPoint> cursorTrail = new ArrayList<>();
    private final List<String> inputEvents = new ArrayList<>();
    private final List<Button> diagnosticButtons = new ArrayList<>();
    private final List<EmbeddedDocument> embeddedDocuments = new ArrayList<>();
    private Button canvasFocusTarget;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
    private Button sfmlButton;
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    private SFMTextEditorReadOnlyChrome.Rect configButtonBounds;
    private SFMTextEditorReadOnlyChrome.Rect doneButtonBounds;
{% else %}
    private Button sfmlButton;
{% endif %}
{% endcase %}
    private double cameraX;
    private double cameraY;
    private double zoom = 1.0D;
    private boolean cameraInitialized;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    private int cameraViewportWidth;
    private int cameraViewportHeight;
{% else %}
{% endif %}
{% endcase %}
    private boolean diagnosticControlsVisible = false;
    private boolean showGrid = false;
    private boolean showCrosshairCoordinates = false;
    private boolean showGlyphBoundingBoxes = false;
    private boolean showCursorTrail = false;
    private boolean hideSelection = false;
    private boolean panning;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_119 %}
    private ca.teamdman.sfm.client.text_editor.SFMTextEditorPointerSettings pointerSettings =
            ca.teamdman.sfm.client.text_editor.SFMTextEditorPointerSettings.DEFAULT;
    private boolean pointerDefaultsLoaded;
{% endif %}
    private java.util.function.Consumer<net.minecraft.resources.ResourceLocation> pointerActionInvoker = ignored -> { };
    private net.minecraft.client.gui.components.Button configButton;
    private net.minecraft.client.gui.components.Button wheelButton;
    private net.minecraft.client.gui.components.Button pointerButton;
    private net.minecraft.client.gui.components.Button doneButton;

    public void setPointerActionInvoker(java.util.function.Consumer<net.minecraft.resources.ResourceLocation> invoker) {
        pointerActionInvoker = java.util.Objects.requireNonNull(invoker);
    }

    public boolean pointerControlAt(double x, double y) {
        return (wheelButton != null && wheelButton.isMouseOver(x, y))
                || (pointerButton != null && pointerButton.isMouseOver(x, y));
    }

{% if features.dev_119 %}
    public Optional<List<Component>> controlTooltipAt(double x, double y) {
        if (configButton != null && configButton.isMouseOver(x, y)) {
            return Optional.of(List.of(
                    ca.teamdman.sfm.client.screen.text_editor.SFMTextEditScreenV1.PROGRAM_EDIT_SCREEN_CONFIG_BUTTON_TOOLTIP.getComponent(),
                    Component.literal("Preferred editor, line numbers, intellisense, and canvas defaults")
            ));
        }
        if (wheelButton != null && wheelButton.isMouseOver(x, y)) {
            return Optional.of(List.of(
                    Component.literal(pointerSettings.wheelZooms() ? "Mouse wheel: Zoom (Z)" : "Mouse wheel: Scroll (S)"),
                    (pointerSettings.wheelZooms()
                            ? ca.teamdman.sfm.client.action.SFMTextEditorPointerAction.ZOOM_STATE
                            : ca.teamdman.sfm.client.action.SFMTextEditorPointerAction.SCROLL_STATE).getComponent()
            ));
        }
        if (pointerButton != null && pointerButton.isMouseOver(x, y)) {
            return Optional.of(List.of(
                    Component.literal(pointerSettings.middlePans() ? "Pan button: Middle drag (M)" : "Pan button: Right drag (R)"),
                    (pointerSettings.middlePans()
                            ? ca.teamdman.sfm.client.action.SFMTextEditorPointerAction.MIDDLE_STATE
                            : ca.teamdman.sfm.client.action.SFMTextEditorPointerAction.RIGHT_STATE).getComponent()
            ));
        }
        if (doneButton != null && doneButton.isMouseOver(x, y)) {
            return Optional.of(List.of(doneButtonTooltip()));
        }
        return Optional.empty();
    }

    public boolean handlesControlScrollZoomAt(double x, double y) {
        if (!isCanvasScrollZoomRegion(x, y, this.width, this.height)) {
            return false;
        }
        for (var child : this.children()) {
            if (child instanceof CanvasFocusTarget) continue;
            if (child instanceof net.minecraft.client.gui.components.AbstractWidget widget && !widget.visible) {
                continue;
            }
            if (child.isMouseOver(x, y)) {
                return false;
            }
        }
        return true;
    }

    static boolean isCanvasScrollZoomRegion(double x, double y, int screenWidth, int screenHeight) {
        int canvasHeight = Math.max(0, screenHeight - 28);
        return x >= 0.0D && x < screenWidth && y >= 0.0D && y < canvasHeight;
    }
{% endif %}

{% if features.dev_119 %}
    public ca.teamdman.sfm.client.text_editor.SFMTextEditorPointerSettings pointerSettings() {
        return pointerSettings;
    }
{% endif %}

{% if features.dev_119 %}
    public void setPointerSettings(ca.teamdman.sfm.client.text_editor.SFMTextEditorPointerSettings settings) {
        pointerSettings = java.util.Objects.requireNonNull(settings);
        pointerDefaultsLoaded = true;
        panning = false;
        if (wheelButton != null) wheelButton.setMessage(Component.literal(settings.wheelZooms() ? "Z" : "S"));
        if (pointerButton != null) pointerButton.setMessage(Component.literal(settings.middlePans() ? "M" : "R"));
    }
{% endif %}

{% if features.dev_119 %}
    public void savePointerDefaults() {
        SFMConfig.CLIENT_TEXT_EDITOR_CONFIG.canvasWheelZooms.set(pointerSettings.wheelZooms());
        SFMConfig.CLIENT_TEXT_EDITOR_CONFIG.canvasMiddlePans.set(pointerSettings.middlePans());
        SFMConfig.CLIENT_TEXT_EDITOR_CONFIG_SPEC.save();
    }
{% endif %}
{% else %}
{% endif %}
{% endcase %}
    private boolean suppressNextNumpadPanChar;
    private boolean initialContentLoaded;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor %}
    private String initialCanvasProjectionText = "";
    private String baselineExactText = "";
    private String exactEditedText;
    private long exactEditedRevision = -1;
    // Disposable presentation cache, not a second undo/selection store. Logical history remains
    // authoritative. Recent range edits can restore their original non-grid geometry on checkout.
    private final java.util.LinkedHashMap<String, List<SFMDrawCanvasModel.CanvasGlyph>> historyLayouts = new java.util.LinkedHashMap<>();
    private SFMDrawCanvasDocumentIndex selectionGeometryIndex;
    private String selectionGeometryText;
    private ca.teamdman.sfm.client.screen.text_editor.SFMTextCanvasGeometry selectionGeometry;
    private SFMExactDocumentSelectionPublication paintedSelectionPublication;
    private List<ca.teamdman.sfm.client.screen.text_editor.SFMTextCanvasGeometry.Rect> paintedSelectionRectangles = List.of();
{% endif %}
    private long contextGeneration;
{% else %}
{% endif %}
{% endcase %}
    private double panAnchorMouseX;
    private double panAnchorMouseY;
    private double panAnchorCameraX;
    private double panAnchorCameraY;
    private boolean grammarPanelVisible;
    private SFMDrawCanvasModel grammarModel = new SFMDrawCanvasModel();
    private Button grammarFocusTarget;
    private double grammarCameraX;
    private double grammarCameraY;
    private double grammarZoom = 1.0D;
    private boolean grammarCameraInitialized;
    private boolean grammarContentLoaded;
    private boolean grammarPanning;
    private double grammarPanAnchorMouseX;
    private double grammarPanAnchorMouseY;
    private double grammarPanAnchorCameraX;
    private double grammarPanAnchorCameraY;
    private boolean draggingGrammarInsert;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    private Optional<Component> saveDiagnostic = Optional.empty();
{% if features.dev_119 %}
    private final ca.teamdman.sfm.client.text_editor.SFMTextDocumentSaveSession asyncSave =
            new ca.teamdman.sfm.client.text_editor.SFMTextDocumentSaveSession();
{% endif %}
{% if features.dev_explorer_editor %}
    private SFMExactDocumentSelectionPublication.State exactDocumentSelectionState =
            SFMExactDocumentSelectionPublication.State.empty();
{% endif %}
{% if features.dev_explorer_editor and features.dev_119 %}
    private PointerSelectionGesture pointerSelectionGesture;
{% endif %}
{% if features.dev_explorer_editor %}
    private Optional<SFMSpatialSemanticContract.FramingObservation> navigationFramingObservation = Optional.empty();
{% endif %}
{% if features.dev_119 and features.dev_explorer_editor %}
    private long javaInteractionRegionRevision = -1L;
    private SFMJavaCanvasInteractionRegions.Index javaInteractionRegionIndex;
{% endif %}
    private Map<SFMDrawCanvasModel.CanvasGlyph, Integer> localSyntaxColours = Map.of();
    private Map<SFMDrawCanvasModel.CanvasGlyph, Component> remoteStyledGlyphs = Map.of();
    private long documentGeneration;
    private final String syntaxOriginId = "sfm:text-editor:" + NEXT_SYNTAX_ORIGIN.incrementAndGet();
{% if features.dev_explorer_editor %}
    private SFMTextEditorSyntaxSession syntaxSession;
    private long lastRequestedSyntaxGeneration;
    private long syntaxRequestStartedNanos;
{% endif %}
    private Optional<Component> syntaxDiagnostic = Optional.empty();
    private Optional<SyntaxPresentationEvidence> syntaxPresentationEvidence = Optional.empty();
{% else %}
{% endif %}
{% endcase %}
    private double grammarInsertStartX;
    private double grammarInsertStartY;
    private EmbeddedDocument resizingEmbeddedDocument;
    private ResizeCorner resizingCorner;
    private double resizeAnchorX;
    private double resizeAnchorY;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    private final SFMDrawCanvasPerformanceTracker performanceTracker = new SFMDrawCanvasPerformanceTracker();
    private ViewportGlyphCache viewportGlyphCache;
    private SelectionHighlightCache selectionHighlightCache;
{% if features.dev_119 and features.dev_explorer_editor %}
    private Optional<SFMSymbolHoverIdentity.TextGlyphRange> symbolHoverUnderline = Optional.empty();
{% endif %}
{% if features.dev_explorer_editor %}
    private List<SFMTextDocumentDecoration> documentDecorations = List.of();
    private final TextHighlightCache textHighlightCache = new TextHighlightCache();
{% endif %}
{% else %}
{% endif %}
{% endcase %}

    public SFMDrawCanvasScreen(Screen previousScreen) {
        this(previousScreen, false);
    }

    public SFMDrawCanvasScreen(Screen previousScreen, boolean pushed) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        super(Component.literal("SFM Draw Canvas"));
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        super(Component.literal("Text Editor v3"));
{% else %}
        super(Component.literal("SFM Draw Canvas"));
{% endif %}
{% endcase %}
        this.previousScreen = previousScreen;
        this.openContext = null;
        this.pushed = pushed;
    }

    public SFMDrawCanvasScreen(
            ISFMTextEditScreenOpenContext openContext,
            Screen previousScreen
    ) {
        this(openContext, previousScreen, false);
    }

    public SFMDrawCanvasScreen(
            ISFMTextEditScreenOpenContext openContext,
            Screen previousScreen,
            boolean pushed
    ) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        super(Component.literal("SFM Draw Canvas"));
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        super(Component.literal("Text Editor v3"));
{% else %}
        super(Component.literal("SFM Draw Canvas"));
{% endif %}
{% endcase %}
        this.previousScreen = previousScreen;
        this.openContext = openContext;
        this.pushed = pushed;
    }

    @Override
    public boolean isPauseScreen() {
        return false;
    }

    @Override
    public void onClose() {
        if (model().cursors().size() > 1) {
            model().collapseToFocusedCursor();
            rememberCursorPosition();
            return;
        }
        if (openContext == null) {
            onTryCloseStandalone();
            return;
        }
        openContext.onTryClose(getCurrentText(), this::finishClose);
    }

    @Override
    public ISFMTextEditScreenOpenContext openContext() {
        return openContext;
    }

    @Override
    public OpenBehaviour openBehaviour() {
        return pushed ? OpenBehaviour.Push : OpenBehaviour.Replace;
    }

    @Override
    protected void init() {
        super.init();
        SFMScreenRenderUtils.enableKeyRepeating();
        loadInitialContent();
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor %}
        ensureRemoteSyntaxHighlighting();
{% endif %}
{% else %}
{% endif %}
{% endcase %}
        initializeCamera();
        canvasFocusTarget = new CanvasFocusTarget(1, 1, Math.max(1, this.width - 2), Math.max(1, this.height - 26), true);
        this.addRenderableWidget(canvasFocusTarget);
        this.setInitialFocus(canvasFocusTarget);
        this.setFocused(canvasFocusTarget);
        canvasFocusTarget.setFocused(true);
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% else %}
        grammarFocusTarget = new CanvasFocusTarget(grammarPanelLeft(), grammarPanelTop(), grammarPanelWidth(), grammarPanelHeight(), false);
        grammarFocusTarget.visible = grammarPanelVisible;
        grammarFocusTarget.active = grammarPanelVisible;
        this.addRenderableWidget(grammarFocusTarget);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        grammarFocusTarget = new CanvasFocusTarget(grammarPanelLeft(), grammarPanelTop(), grammarPanelWidth(), grammarPanelHeight(), false);
        grammarFocusTarget.visible = grammarPanelVisible;
        grammarFocusTarget.active = grammarPanelVisible;
        this.addRenderableWidget(grammarFocusTarget);
{% endcase %}
        diagnosticButtons.clear();
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_119 %}
        if (!pointerDefaultsLoaded) {
            setPointerSettings(new ca.teamdman.sfm.client.text_editor.SFMTextEditorPointerSettings(
                    SFMConfig.CLIENT_TEXT_EDITOR_CONFIG.canvasWheelZooms.get(),
                    SFMConfig.CLIENT_TEXT_EDITOR_CONFIG.canvasMiddlePans.get()));
        }
{% endif %}
{% else %}
{% endif %}
{% endcase %}
        addDiagnosticButton(8, 8, () -> showCrosshairCoordinates, value -> showCrosshairCoordinates = value, "Coords");
        addDiagnosticButton(8, 32, () -> showGlyphBoundingBoxes, value -> showGlyphBoundingBoxes = value, "Glyph Bounds");
        addDiagnosticButton(8, 56, () -> showCursorTrail, value -> showCursorTrail = value, "Cursor Trail");
        addDiagnosticButton(8, 80, () -> showGrid, value -> showGrid = value, "Grid");
        addDiagnosticButton(8, 104, () -> hideSelection, value -> hideSelection = value, "Hide Selection");
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        configButtonBounds = null;
        configButton = null;
        wheelButton = null;
        pointerButton = null;
        doneButton = null;
{% else %}
{% endif %}
{% endcase %}
        if (openContext != null) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            configButtonBounds = new SFMTextEditorReadOnlyChrome.Rect(4, this.height - 24, 16, 20);
{% else %}
{% endif %}
{% endcase %}
            Button builtConfigButton = new SFMButtonBuilder()
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
                    .setPosition(4, this.height - 24)
                    .setSize(16, 20)
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
                    .setPosition(configButtonBounds.x(), configButtonBounds.y())
                    .setSize(configButtonBounds.width(), configButtonBounds.height())
{% else %}
                    .setPosition(4, this.height - 24)
                    .setSize(16, 20)
{% endif %}
{% endcase %}
                    .setText(Component.literal("#"))
                    .setTooltip(
                            this,
                            font,
                            ca.teamdman.sfm.client.screen.text_editor.SFMTextEditScreenV1.PROGRAM_EDIT_SCREEN_CONFIG_BUTTON_TOOLTIP
                    )
                    .setOnPress(button -> SFMScreenChangeHelpers.setOrPushScreen(new SFMTextEditorConfigScreen(
                            this,
                            SFMConfig.CLIENT_TEXT_EDITOR_CONFIG,
                            () -> { }
                    )))
                    .build();
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            configButton = builtConfigButton;
{% endif %}
{% endcase %}
            this.addRenderableWidget(builtConfigButton);
        }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_119 and features.dev_core %}
        if (openContext != null) {
            wheelButton = new SFMButtonBuilder().setPosition(22, this.height - 24).setSize(20, 20)
                    .setText(Component.literal(pointerSettings.wheelZooms() ? "Z" : "S"))
                    .setTooltipSupplier(this, font, () -> (pointerSettings.wheelZooms()
                            ? ca.teamdman.sfm.client.action.SFMTextEditorPointerAction.ZOOM_STATE
                            : ca.teamdman.sfm.client.action.SFMTextEditorPointerAction.SCROLL_STATE).getComponent())
                    .setOnPress(button -> pointerActionInvoker.accept(
                            ca.teamdman.sfm.common.util.SFMResourceLocation.fromNamespaceAndPath("sfm", "document/pointer/wheel")))
                    .build();
            pointerButton = new SFMButtonBuilder().setPosition(44, this.height - 24).setSize(20, 20)
                    .setText(Component.literal(pointerSettings.middlePans() ? "M" : "R"))
                    .setTooltipSupplier(this, font, () -> (pointerSettings.middlePans()
                            ? ca.teamdman.sfm.client.action.SFMTextEditorPointerAction.MIDDLE_STATE
                            : ca.teamdman.sfm.client.action.SFMTextEditorPointerAction.RIGHT_STATE).getComponent())
                    .setOnPress(button -> pointerActionInvoker.accept(
                            ca.teamdman.sfm.common.util.SFMResourceLocation.fromNamespaceAndPath("sfm", "document/pointer/buttons")))
                    .build();
            this.addRenderableWidget(wheelButton);
            this.addRenderableWidget(pointerButton);
        }
{% endif %}
        doneButtonBounds = new SFMTextEditorReadOnlyChrome.Rect(this.width - 88, this.height - 24, 80, 20);
{% else %}
        sfmlButton = new SFMButtonBuilder()
                .setPosition(this.width - 140, this.height - 24)
                .setSize(48, 20)
                .setText(Component.literal("SFML"))
                .setOnPress(button -> { })
                .setTooltip(this, font, sfmlButtonTooltip())
                .build();
        this.addRenderableWidget(sfmlButton);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        sfmlButton = new SFMButtonBuilder()
                .setPosition(this.width - 140, this.height - 24)
                .setSize(48, 20)
                .setText(Component.literal("SFML"))
                .setOnPress(button -> { })
                .setTooltip(this, font, sfmlButtonTooltip())
                .build();
        this.addRenderableWidget(sfmlButton);
{% endcase %}
        Button builtDoneButton = new SFMButtonBuilder()
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
                .setPosition(doneButtonBounds.x(), doneButtonBounds.y())
                .setSize(doneButtonBounds.width(), doneButtonBounds.height())
{% else %}
                .setPosition(this.width - 88, this.height - 24)
                .setSize(80, 20)
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
                .setPosition(this.width - 88, this.height - 24)
                .setSize(80, 20)
{% endcase %}
                .setText(CommonComponents.GUI_DONE)
                .setOnPress(button -> this.saveDocumentAndClose())
                .setTooltip(this, font, doneButtonTooltip())
                .build();
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        doneButton = builtDoneButton;
{% endif %}
{% endcase %}
        this.addRenderableWidget(builtDoneButton);
        refreshDiagnosticControls();
    }

    @Override
{% case minecraft_version %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
    public void extractRenderState(
            GuiGraphicsExtractor guiGraphics,
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
    public void render(
            GuiGraphics guiGraphics,
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    public void render(
{% if targets.mc_1_21_1 %}
            GuiGraphics poseStack,
{% else %}
            PoseStack poseStack,
{% endif %}
{% else %}
    public void render(
            GuiGraphics guiGraphics,
{% endif %}
{% endcase %}
            int mouseX,
            int mouseY,
            float partialTick
    ) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        guiGraphics.fill( 0, 0, this.width, this.height, BACKGROUND);
        if (showGrid) {
            renderGrid(guiGraphics);
        }
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        long frameStartedNanos = System.nanoTime();
        long frameAllocatedBefore = performanceTracker.allocationCheckpoint();
{% if features.dev_119 and features.dev_explorer_editor %}
        if (splitCanvas != null) {
            fill(poseStack, 0, 0, this.width, this.height, BACKGROUND);
            pushCanvasScissor(poseStack, 0, 0, width, Math.max(0, height - 28));
            try {
                splitCanvas.render(poseStack, canvasToScreenX(0), canvasToScreenY(0), zoom, Math.max(0, height - 28));
            } finally {
                popCanvasScissor(poseStack);
            }
            renderReadOnlyChrome(poseStack);
            super.render(poseStack, mouseX, mouseY, partialTick);
{% if targets.mc_1_19_2 %}
            if (this.pushed) {
                SFMWidgetUtils.renderChildTooltips(poseStack, mouseX, mouseY, this.renderables);
            }
{% endif %}
            return;
        }
{% endif %}
{% else %}
        guiGraphics.fill( 0, 0, this.width, this.height, BACKGROUND);
        if (showGrid) {
            renderGrid(guiGraphics);
        }
{% endif %}
{% endcase %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        ResolvedViewportGlyphs viewport = resolveViewportGlyphs();
        List<SFMDrawCanvasModel.CanvasGlyph> visibleGlyphs = viewport.slice().glyphs();
        fill(poseStack, 0, 0, this.width, this.height, BACKGROUND);
        pushCanvasScissor(poseStack, 0, 0, width, Math.max(0, height - 28));
        try {
            if (showGrid) {
                renderGrid(poseStack);
            }
            if (showCursorTrail) {
                renderCursorTrail(poseStack);
            }
{% if features.dev_explorer_editor %}
            renderDocumentDecorationBackgrounds(poseStack);
{% endif %}
{% if features.dev_explorer_editor %}
            renderExactDocumentSelections(poseStack);
{% endif %}
            renderGlyphs(poseStack, visibleGlyphs);
{% if features.dev_explorer_editor %}
            renderDocumentDecorationUnderlines(poseStack);
{% endif %}
{% if features.dev_119 and features.dev_explorer_editor %}
            renderSymbolHoverUnderline(poseStack, visibleGlyphs);
{% endif %}
            if (!hideSelection) {
                renderGlyphSelectionHighlights(poseStack, visibleGlyphs);
            }
            if (showGlyphBoundingBoxes) {
                renderGlyphBoundingBoxes(poseStack, visibleGlyphs);
            }
            renderCanvasCursor(poseStack);
        } finally {
            popCanvasScissor(poseStack);
{% else %}
        if (showCursorTrail) {
            renderCursorTrail(guiGraphics);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        if (showCursorTrail) {
            renderCursorTrail(guiGraphics);
{% endcase %}
        }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% else %}
        renderEmbeddedDocuments(guiGraphics);
        renderGlyphs(guiGraphics);
        if (!hideSelection) {
            renderGlyphSelectionHighlights(guiGraphics);
        }
        if (showGlyphBoundingBoxes) {
            renderGlyphBoundingBoxes(guiGraphics);
        }
        renderCanvasCursor(guiGraphics);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        renderEmbeddedDocuments(guiGraphics);
        renderGlyphs(guiGraphics);
        if (!hideSelection) {
            renderGlyphSelectionHighlights(guiGraphics);
        }
        if (showGlyphBoundingBoxes) {
            renderGlyphBoundingBoxes(guiGraphics);
        }
        renderCanvasCursor(guiGraphics);
{% endcase %}
        if (showCrosshairCoordinates) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            renderHud(guiGraphics);
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            renderHud(poseStack);
{% else %}
            renderHud(guiGraphics);
{% endif %}
{% endcase %}
        }
        if (diagnosticControlsVisible) {
{% case minecraft_version %}
{% when "26.1.2" %}
            renderInputDiagnostics(guiGraphics);
        }
        if (grammarPanelVisible) {
            renderGrammarPanel(guiGraphics);
        }
        super.extractRenderState(guiGraphics, mouseX, mouseY, partialTick);
        if (draggingGrammarInsert) {
            renderGrammarInsertDrag(guiGraphics, mouseX, mouseY);
        }
        if (grammarPanelVisible && isGrammarPanelFocused()) {
            renderReadOnlyMessage(guiGraphics);
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
            renderInputDiagnostics(guiGraphics);
        }
        if (grammarPanelVisible) {
            renderGrammarPanel(guiGraphics);
        }
        super.render(guiGraphics, mouseX, mouseY, partialTick);
        if (draggingGrammarInsert) {
            renderGrammarInsertDrag(guiGraphics, mouseX, mouseY);
        }
        if (grammarPanelVisible && isGrammarPanelFocused()) {
            renderReadOnlyMessage(guiGraphics);
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            renderInputDiagnostics(poseStack);
{% else %}
            renderInputDiagnostics(guiGraphics);
        }
        if (grammarPanelVisible) {
            renderGrammarPanel(guiGraphics);
        }
        super.render(guiGraphics, mouseX, mouseY, partialTick);
        if (draggingGrammarInsert) {
            renderGrammarInsertDrag(guiGraphics, mouseX, mouseY);
        }
        if (grammarPanelVisible && isGrammarPanelFocused()) {
            renderReadOnlyMessage(guiGraphics);
{% endif %}
{% endcase %}
        }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        renderSaveDiagnostic(poseStack);
        renderSyntaxDiagnostic(poseStack);
        renderReadOnlyChrome(poseStack);
{% if targets.mc_1_21_1 and features.inspection_workspace %}
        // Screen.render applies 1.21.1 background blur after this embedded canvas
        // has drawn its text. The workspace already rendered the background.
        for (var renderable : this.renderables) {
            renderable.render(poseStack, mouseX, mouseY, partialTick);
        }
{% else %}
        super.render(poseStack, mouseX, mouseY, partialTick);
{% if targets.mc_1_19_2 %}
        if (this.pushed) {
            SFMWidgetUtils.renderChildTooltips(poseStack, mouseX, mouseY, this.renderables);
        }
{% endif %}
{% endif %}
        performanceTracker.frame(
                frameStartedNanos,
                System.nanoTime(),
                viewport.slice(),
                viewport.rebuilt(),
                frameAllocatedBefore
        );
{% else %}
{% endif %}
{% endcase %}
    }

    @Override
    public void mouseMoved(
            double mouseX,
            double mouseY
    ) {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        performanceTracker.inputReceived(System.nanoTime());
        try {
            super.mouseMoved(mouseX, mouseY);
        } finally {
            performanceTracker.inputApplied(System.nanoTime());
        }
{% else %}
        super.mouseMoved(mouseX, mouseY);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        super.mouseMoved(mouseX, mouseY);
{% endcase %}
    }

    @Override
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
{% endcase %}
    public boolean mouseClicked(
{% case minecraft_version %}
{% when "26.1.2" %}
            MouseButtonEvent event,
            boolean doubleClick
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
            double mouseX,
            double mouseY,
            int button
{% endcase %}
    ) {
{% case minecraft_version %}
{% when "26.1.2" %}
        double mouseX = event.x();
        double mouseY = event.y();
        int button = event.button();
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && sfmlButton != null && sfmlButton.isMouseOver(mouseX, mouseY)) {
            beginGrammarInsertDrag(mouseX, mouseY);
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && beginEmbeddedDocumentResize(mouseX, mouseY)) {
            focusMainCanvas();
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && super.mouseClicked(event, doubleClick)) {
            return true;
        }
        if (grammarPanelVisible && isInGrammarPanel(mouseX, mouseY)) {
            if (button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE) {
                beginGrammarPan(mouseX, mouseY);
                focusGrammarPanel();
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && sfmlButton != null && sfmlButton.isMouseOver(mouseX, mouseY)) {
            beginGrammarInsertDrag(mouseX, mouseY);
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && beginEmbeddedDocumentResize(mouseX, mouseY)) {
            focusMainCanvas();
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && super.mouseClicked(mouseX, mouseY, button)) {
            return true;
        }
        if (grammarPanelVisible && isInGrammarPanel(mouseX, mouseY)) {
            if (button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE) {
                beginGrammarPan(mouseX, mouseY);
                focusGrammarPanel();
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        performanceTracker.inputReceived(System.nanoTime());
        try {
{% if features.dev_explorer_editor and features.dev_119 %}
            if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT) pointerSelectionGesture = null;
{% endif %}
            if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && super.mouseClicked(mouseX, mouseY, button)) {
                return true;
            }
{% if features.dev_119 and features.dev_explorer_editor %}
            if (splitCanvas != null && button == GLFW.GLFW_MOUSE_BUTTON_LEFT)
                return splitCanvas.press(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
{% endif %}
{% if features.dev_119 %}
            if (button == pointerSettings.panButton()) {
{% else %}
            if (button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE) {
{% endif %}
                beginPan(mouseX, mouseY);
                focusMainCanvas();
{% else %}
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && sfmlButton != null && sfmlButton.isMouseOver(mouseX, mouseY)) {
            beginGrammarInsertDrag(mouseX, mouseY);
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && beginEmbeddedDocumentResize(mouseX, mouseY)) {
            focusMainCanvas();
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && super.mouseClicked(mouseX, mouseY, button)) {
            return true;
        }
        if (grammarPanelVisible && isInGrammarPanel(mouseX, mouseY)) {
            if (button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE) {
                beginGrammarPan(mouseX, mouseY);
                focusGrammarPanel();
{% endif %}
{% endcase %}
                return true;
            }
            if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
                grammarModel.setActiveCursors(grammarScreenToCanvasX(mouseX), grammarScreenToCanvasY(mouseY));
                focusGrammarPanel();
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
                if (hasAltDown()) {
                    model().addCursor(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
                } else if (hasControlDown()) {
                    model().setAllCursors(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
                } else {
{% if features.dev_explorer_editor and features.dev_119 %}
                    beginPointerSelection(mouseX, mouseY);
{% else %}
                    model().setActiveCursors(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
                    focusMainCanvas();
                    rememberCursorPosition();
{% endif %}
                    return true;
                }
                focusMainCanvas();
                rememberCursorPosition();
{% else %}
                grammarModel.setActiveCursors(grammarScreenToCanvasX(mouseX), grammarScreenToCanvasY(mouseY));
                focusGrammarPanel();
{% endif %}
{% endcase %}
                return true;
            }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            return super.mouseClicked(mouseX, mouseY, button);
        } finally {
            performanceTracker.inputApplied(System.nanoTime());
{% else %}
{% endif %}
{% endcase %}
        }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% else %}
        if (button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE) {
            beginPan(mouseX, mouseY);
            focusMainCanvas();
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT) {
            if (hasAltDown()) {
                model().addCursor(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
            } else if (hasControlDown()) {
                model().setAllCursors(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
            } else {
                model().setActiveCursors(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
            }
            focusMainCanvas();
            rememberCursorPosition();
            return true;
        }
        return super.mouseClicked(mouseX, mouseY, button);
{% endif %}
{% when "26.1.2" %}
        if (button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE) {
            beginPan(mouseX, mouseY);
            focusMainCanvas();
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT) {
            if (event.hasAltDown()) {
                model().addCursor(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
            } else if (event.hasControlDown()) {
                model().setAllCursors(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
            } else {
                model().setActiveCursors(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
            }
            focusMainCanvas();
            rememberCursorPosition();
            return true;
        }
        return super.mouseClicked(event, doubleClick);
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
        if (button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE) {
            beginPan(mouseX, mouseY);
            focusMainCanvas();
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT) {
            if (hasAltDown()) {
                model().addCursor(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
            } else if (hasControlDown()) {
                model().setAllCursors(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
            } else {
                model().setActiveCursors(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
            }
            focusMainCanvas();
            rememberCursorPosition();
            return true;
        }
        return super.mouseClicked(mouseX, mouseY, button);
{% endcase %}
    }

    @Override
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
{% endcase %}
    public boolean mouseDragged(
{% case minecraft_version %}
{% when "26.1.2" %}
            MouseButtonEvent event,
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
            double mouseX,
            double mouseY,
            int button,
{% endcase %}
            double dragX,
            double dragY
    ) {
{% case minecraft_version %}
{% when "26.1.2" %}
        double mouseX = event.x();
        double mouseY = event.y();
        int button = event.button();
        if (panning && button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE) {
            cameraX = panAnchorCameraX - (mouseX - panAnchorMouseX) / zoom;
            cameraY = panAnchorCameraY - (mouseY - panAnchorMouseY) / zoom;
            model().setCursor(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
            rememberCursorPosition();
            return true;
        }
        if (resizingEmbeddedDocument != null && button == GLFW.GLFW_MOUSE_BUTTON_LEFT) {
            resizeEmbeddedDocument(mouseX, mouseY);
            return true;
        }
        if (grammarPanning && button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE) {
            grammarCameraX = grammarPanAnchorCameraX - (mouseX - grammarPanAnchorMouseX) / grammarZoom;
            grammarCameraY = grammarPanAnchorCameraY - (mouseY - grammarPanAnchorMouseY) / grammarZoom;
            grammarModel.setCursor(grammarScreenToCanvasX(mouseX), grammarScreenToCanvasY(mouseY));
            return true;
        }
        if (draggingGrammarInsert && button == GLFW.GLFW_MOUSE_BUTTON_LEFT) {
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT) {
            if (grammarPanelVisible && isInGrammarPanel(mouseX, mouseY)) {
                grammarModel.setActiveCursors(grammarScreenToCanvasX(mouseX), grammarScreenToCanvasY(mouseY));
                focusGrammarPanel();
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
        if (panning && button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE) {
            cameraX = panAnchorCameraX - (mouseX - panAnchorMouseX) / zoom;
            cameraY = panAnchorCameraY - (mouseY - panAnchorMouseY) / zoom;
            model().setCursor(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
            rememberCursorPosition();
            return true;
        }
        if (resizingEmbeddedDocument != null && button == GLFW.GLFW_MOUSE_BUTTON_LEFT) {
            resizeEmbeddedDocument(mouseX, mouseY);
            return true;
        }
        if (grammarPanning && button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE) {
            grammarCameraX = grammarPanAnchorCameraX - (mouseX - grammarPanAnchorMouseX) / grammarZoom;
            grammarCameraY = grammarPanAnchorCameraY - (mouseY - grammarPanAnchorMouseY) / grammarZoom;
            grammarModel.setCursor(grammarScreenToCanvasX(mouseX), grammarScreenToCanvasY(mouseY));
            return true;
        }
        if (draggingGrammarInsert && button == GLFW.GLFW_MOUSE_BUTTON_LEFT) {
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT) {
            if (grammarPanelVisible && isInGrammarPanel(mouseX, mouseY)) {
                grammarModel.setActiveCursors(grammarScreenToCanvasX(mouseX), grammarScreenToCanvasY(mouseY));
                focusGrammarPanel();
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        performanceTracker.inputReceived(System.nanoTime());
        try {
{% if features.dev_119 and features.dev_explorer_editor %}
            if (splitCanvas != null && button == GLFW.GLFW_MOUSE_BUTTON_LEFT)
                return splitCanvas.drag(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
{% endif %}
{% if features.dev_119 %}
            if (panning && button == pointerSettings.panButton()) {
{% else %}
            if (panning && button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE) {
{% endif %}
                cameraX = panAnchorCameraX - (mouseX - panAnchorMouseX) / zoom;
                cameraY = panAnchorCameraY - (mouseY - panAnchorMouseY) / zoom;
                model().setCursor(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
                rememberCursorPosition();
{% else %}
        if (panning && button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE) {
            cameraX = panAnchorCameraX - (mouseX - panAnchorMouseX) / zoom;
            cameraY = panAnchorCameraY - (mouseY - panAnchorMouseY) / zoom;
            model().setCursor(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
            rememberCursorPosition();
            return true;
        }
        if (resizingEmbeddedDocument != null && button == GLFW.GLFW_MOUSE_BUTTON_LEFT) {
            resizeEmbeddedDocument(mouseX, mouseY);
            return true;
        }
        if (grammarPanning && button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE) {
            grammarCameraX = grammarPanAnchorCameraX - (mouseX - grammarPanAnchorMouseX) / grammarZoom;
            grammarCameraY = grammarPanAnchorCameraY - (mouseY - grammarPanAnchorMouseY) / grammarZoom;
            grammarModel.setCursor(grammarScreenToCanvasX(mouseX), grammarScreenToCanvasY(mouseY));
            return true;
        }
        if (draggingGrammarInsert && button == GLFW.GLFW_MOUSE_BUTTON_LEFT) {
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT) {
            if (grammarPanelVisible && isInGrammarPanel(mouseX, mouseY)) {
                grammarModel.setActiveCursors(grammarScreenToCanvasX(mouseX), grammarScreenToCanvasY(mouseY));
                focusGrammarPanel();
{% endif %}
{% endcase %}
                return true;
            }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT) {
{% if features.dev_explorer_editor and features.dev_119 %}
                if (pointerSelectionGesture != null) {
                    return updatePointerSelection(mouseX, mouseY);
                } else if (hasAltDown()) {
{% else %}
                if (hasAltDown()) {
{% endif %}
                    model().addCursorAvoidingCrowding(
                            screenToCanvasX(mouseX),
                            screenToCanvasY(mouseY),
                            this.font.width("W"),
                            this.font.lineHeight
                    );
                } else {
                    model().setActiveCursors(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
                }
                focusMainCanvas();
                rememberCursorPosition();
                return true;
{% else %}
            if (hasAltDown()) {
                model().addCursorAvoidingCrowding(
                        screenToCanvasX(mouseX),
                        screenToCanvasY(mouseY),
                        this.font.width("W"),
                        this.font.lineHeight
                );
            } else {
                model().setActiveCursors(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
{% endif %}
{% when "26.1.2" %}
            if (event.hasAltDown()) {
                model().addCursorAvoidingCrowding(
                        screenToCanvasX(mouseX),
                        screenToCanvasY(mouseY),
                        this.font.width("W"),
                        this.font.lineHeight
                );
            } else {
                model().setActiveCursors(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
            if (hasAltDown()) {
                model().addCursorAvoidingCrowding(
                        screenToCanvasX(mouseX),
                        screenToCanvasY(mouseY),
                        this.font.width("W"),
                        this.font.lineHeight
                );
            } else {
                model().setActiveCursors(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
{% endcase %}
            }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            focusMainCanvas();
            rememberCursorPosition();
            return true;
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            return super.mouseDragged(mouseX, mouseY, button, dragX, dragY);
        } finally {
            performanceTracker.inputApplied(System.nanoTime());
{% else %}
            focusMainCanvas();
            rememberCursorPosition();
            return true;
{% endif %}
{% endcase %}
        }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% else %}
        return super.mouseDragged(mouseX, mouseY, button, dragX, dragY);
{% endif %}
{% when "26.1.2" %}
        return super.mouseDragged(event, dragX, dragY);
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
        return super.mouseDragged(mouseX, mouseY, button, dragX, dragY);
{% endcase %}
    }

    @Override
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
{% endcase %}
    public boolean mouseReleased(
{% case minecraft_version %}
{% when "26.1.2" %}
            MouseButtonEvent event
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
            double mouseX,
            double mouseY,
            int button
{% endcase %}
    ) {
{% case minecraft_version %}
{% when "26.1.2" %}
        double mouseX = event.x();
        double mouseY = event.y();
        int button = event.button();
        if (button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE && panning) {
            panning = false;
            return true;
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
        if (button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE && panning) {
            panning = false;
            return true;
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        performanceTracker.inputReceived(System.nanoTime());
        try {
{% if features.dev_119 and features.dev_explorer_editor %}
            if (splitCanvas != null && button == GLFW.GLFW_MOUSE_BUTTON_LEFT)
                return splitCanvas.release(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
{% endif %}
{% if features.dev_119 %}
            if (button == pointerSettings.panButton() && panning) {
{% else %}
            if (button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE && panning) {
{% endif %}
                panning = false;
                return true;
            }
{% if features.dev_explorer_editor and features.dev_119 %}
            if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && pointerSelectionGesture != null) {
                updatePointerSelection(mouseX, mouseY);
{% if features.dev_explorer_editor and features.dev_119 %}
                pointerSelectionGesture = null;
{% endif %}
                return true;
            }
{% endif %}
            return super.mouseReleased(mouseX, mouseY, button);
        } finally {
            performanceTracker.inputApplied(System.nanoTime());
{% else %}
        if (button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE && panning) {
            panning = false;
            return true;
{% endif %}
{% endcase %}
        }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% else %}
        if (button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE && grammarPanning) {
            grammarPanning = false;
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && resizingEmbeddedDocument != null) {
            resizingEmbeddedDocument.fitContent(this.font.lineHeight);
            resizingEmbeddedDocument = null;
            resizingCorner = null;
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && draggingGrammarInsert) {
            finishGrammarInsertDrag(mouseX, mouseY);
            return true;
        }
        return super.mouseReleased(mouseX, mouseY, button);
{% endif %}
{% when "26.1.2" %}
        if (button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE && grammarPanning) {
            grammarPanning = false;
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && resizingEmbeddedDocument != null) {
            resizingEmbeddedDocument.fitContent(this.font.lineHeight);
            resizingEmbeddedDocument = null;
            resizingCorner = null;
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && draggingGrammarInsert) {
            finishGrammarInsertDrag(mouseX, mouseY);
            return true;
        }
        return super.mouseReleased(event);
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
        if (button == GLFW.GLFW_MOUSE_BUTTON_MIDDLE && grammarPanning) {
            grammarPanning = false;
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && resizingEmbeddedDocument != null) {
            resizingEmbeddedDocument.fitContent(this.font.lineHeight);
            resizingEmbeddedDocument = null;
            resizingCorner = null;
            return true;
        }
        if (button == GLFW.GLFW_MOUSE_BUTTON_LEFT && draggingGrammarInsert) {
            finishGrammarInsertDrag(mouseX, mouseY);
            return true;
        }
        return super.mouseReleased(mouseX, mouseY, button);
{% endcase %}
    }

    @Override
{% case minecraft_version %}
{% when "1.20", "1.20.1" %}
    @MCVersionDependentBehaviour
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% else %}
    @MCVersionDependentBehaviour
{% endif %}
{% when "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
    @MCVersionDependentBehaviour
{% endcase %}
    public boolean mouseScrolled(
            double mouseX,
            double mouseY,
{% case minecraft_version %}
{% when "1.20", "1.20.1" %}
            double delta
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if targets.mc_1_21_1 %}
            double horizontalDelta, double delta
{% else %}
            double delta
{% endif %}
{% else %}
            double deltaX,
            double deltaY
{% endif %}
{% when "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            double deltaX,
            double deltaY
{% endcase %}
    ) {
{% case minecraft_version %}
{% when "1.20", "1.20.1" %}
        if (delta == 0.0D) {
            {% if targets.mc_1_21_1 %}
            return super.mouseScrolled(mouseX, mouseY, horizontalDelta, delta);
{% else %}
            return super.mouseScrolled(mouseX, mouseY, delta);
{% endif %}
        }
        if (grammarPanelVisible && isInGrammarPanel(mouseX, mouseY)) {
            double focusX = grammarScreenToCanvasX(mouseX);
            double focusY = grammarScreenToCanvasY(mouseY);
            double scaleFactor = Math.pow(ZOOM_STEP, delta);
            grammarZoom = Mth.clamp(grammarZoom * scaleFactor, MIN_ZOOM, MAX_ZOOM);
            grammarCameraX = focusX - (mouseX - grammarPanelCenterX()) / grammarZoom;
            grammarCameraY = focusY - (mouseY - grammarPanelCenterY()) / grammarZoom;
            grammarModel.setCursor(focusX, focusY);
            focusGrammarPanel();
{% when "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        if (deltaY == 0.0D) {
            return super.mouseScrolled(mouseX, mouseY, deltaX, deltaY);
        }
        if (grammarPanelVisible && isInGrammarPanel(mouseX, mouseY)) {
            double focusX = grammarScreenToCanvasX(mouseX);
            double focusY = grammarScreenToCanvasY(mouseY);
            double scaleFactor = Math.pow(ZOOM_STEP, deltaY);
            grammarZoom = Mth.clamp(grammarZoom * scaleFactor, MIN_ZOOM, MAX_ZOOM);
            grammarCameraX = focusX - (mouseX - grammarPanelCenterX()) / grammarZoom;
            grammarCameraY = focusY - (mouseY - grammarPanelCenterY()) / grammarZoom;
            grammarModel.setCursor(focusX, focusY);
            focusGrammarPanel();
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        performanceTracker.inputReceived(System.nanoTime());
        try {
            if (delta == 0.0D) {
                {% if targets.mc_1_21_1 %}
            return super.mouseScrolled(mouseX, mouseY, horizontalDelta, delta);
{% else %}
            return super.mouseScrolled(mouseX, mouseY, delta);
{% endif %}
            }
            double focusX = screenToCanvasX(mouseX);
            double focusY = screenToCanvasY(mouseY);
{% if features.dev_119 %}
            boolean controlZoom = ca.teamdman.sfm.client.input.SFMPointerInputModifiers.isDown(
                    GLFW.GLFW_MOD_CONTROL, Screen::hasControlDown)
                    && handlesControlScrollZoomAt(mouseX, mouseY);
            if (!pointerSettings.wheelZooms() && !controlZoom) {
                double distance = delta * 36.0D / zoom;
{% if features.dev_119 %}
                boolean shift = ca.teamdman.sfm.client.input.SFMPointerInputModifiers.isDown(
                        GLFW.GLFW_MOD_SHIFT, Screen::hasShiftDown);
{% else %}
                boolean shift = Screen.hasShiftDown();
{% endif %}
                if (shift) cameraX -= distance;
                else cameraY -= distance;
                return true;
            }
{% endif %}
            double scaleFactor = Math.pow(ZOOM_STEP, delta);
            zoom = Mth.clamp(zoom * scaleFactor, MIN_ZOOM, MAX_ZOOM);
            cameraX = focusX - (mouseX - this.width / 2.0D) / zoom;
            cameraY = focusY - (mouseY - this.height / 2.0D) / zoom;
            model().setCursor(focusX, focusY);
            rememberCursorPosition();
{% else %}
        if (deltaY == 0.0D) {
            return super.mouseScrolled(mouseX, mouseY, deltaX, deltaY);
        }
        if (grammarPanelVisible && isInGrammarPanel(mouseX, mouseY)) {
            double focusX = grammarScreenToCanvasX(mouseX);
            double focusY = grammarScreenToCanvasY(mouseY);
            double scaleFactor = Math.pow(ZOOM_STEP, deltaY);
            grammarZoom = Mth.clamp(grammarZoom * scaleFactor, MIN_ZOOM, MAX_ZOOM);
            grammarCameraX = focusX - (mouseX - grammarPanelCenterX()) / grammarZoom;
            grammarCameraY = focusY - (mouseY - grammarPanelCenterY()) / grammarZoom;
            grammarModel.setCursor(focusX, focusY);
            focusGrammarPanel();
{% endif %}
{% endcase %}
            return true;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        } finally {
            performanceTracker.inputApplied(System.nanoTime());
{% else %}
{% endif %}
{% endcase %}
        }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% else %}
        double focusX = screenToCanvasX(mouseX);
        double focusY = screenToCanvasY(mouseY);
        double scaleFactor = Math.pow(ZOOM_STEP, deltaY);
        zoom = Mth.clamp(zoom * scaleFactor, MIN_ZOOM, MAX_ZOOM);
        cameraX = focusX - (mouseX - this.width / 2.0D) / zoom;
        cameraY = focusY - (mouseY - this.height / 2.0D) / zoom;
        model().setCursor(focusX, focusY);
        rememberCursorPosition();
        return true;
{% endif %}
{% when "1.20", "1.20.1" %}
        double focusX = screenToCanvasX(mouseX);
        double focusY = screenToCanvasY(mouseY);
        double scaleFactor = Math.pow(ZOOM_STEP, delta);
        zoom = Mth.clamp(zoom * scaleFactor, MIN_ZOOM, MAX_ZOOM);
        cameraX = focusX - (mouseX - this.width / 2.0D) / zoom;
        cameraY = focusY - (mouseY - this.height / 2.0D) / zoom;
        model().setCursor(focusX, focusY);
        rememberCursorPosition();
        return true;
{% when "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        double focusX = screenToCanvasX(mouseX);
        double focusY = screenToCanvasY(mouseY);
        double scaleFactor = Math.pow(ZOOM_STEP, deltaY);
        zoom = Mth.clamp(zoom * scaleFactor, MIN_ZOOM, MAX_ZOOM);
        cameraX = focusX - (mouseX - this.width / 2.0D) / zoom;
        cameraY = focusY - (mouseY - this.height / 2.0D) / zoom;
        model().setCursor(focusX, focusY);
        rememberCursorPosition();
        return true;
{% endcase %}
    }

    @Override
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
{% endcase %}
    public boolean charTyped(
{% case minecraft_version %}
{% when "26.1.2" %}
            CharacterEvent event
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
            char codePoint,
            int modifiers
{% endcase %}
    ) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
{% when "26.1.2" %}
        int codePoint = event.codepoint();
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        performanceTracker.inputReceived(System.nanoTime());
        try {
{% else %}
{% endif %}
{% endcase %}
        if (suppressNextNumpadPanChar) {
            suppressNextNumpadPanChar = false;
            if (codePoint >= '0' && codePoint <= '9') {
                rememberInputEvent(String.format("charTyped suppressed numpad pan '%s'", Character.toString(codePoint)));
                return true;
            }
        }
        if (Character.isISOControl(codePoint)) {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
            return super.charTyped(codePoint, modifiers);
{% when "26.1.2" %}
            return super.charTyped(event);
{% endcase %}
        }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        if (isGrammarPanelFocused()) {
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        if (openContext != null && openContext.readOnly()) {
{% else %}
        if (isGrammarPanelFocused()) {
{% endif %}
{% endcase %}
            return true;
        }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
        String text = Character.toString(codePoint);
        rememberInputEvent(String.format("charTyped '%s' U+%04X modifiers=%s", text, (int) codePoint, modifierText(modifiers)));
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        String text = Character.toString(codePoint);
        rememberInputEvent(String.format("charTyped '%s' U+%04X modifiers=%s", text, (int) codePoint, modifierText(modifiers)));
{% if features.dev_explorer_editor %}
        if (replaceExactSelectionText(text, false)) return true;
{% endif %}
{% else %}
        String text = Character.toString(codePoint);
        rememberInputEvent(String.format("charTyped '%s' U+%04X modifiers=%s", text, (int) codePoint, modifierText(modifiers)));
{% endif %}
{% when "26.1.2" %}
        String text = event.codepointAsString();
        rememberInputEvent(String.format("charTyped '%s' U+%04X", text, codePoint));
{% endcase %}
        model().typeGlyph(text, this.font.width(text), this.font.lineHeight);
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        documentChanged();
{% else %}
{% endif %}
{% endcase %}
        rememberCursorPosition();
        return true;
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        } finally {
            performanceTracker.inputApplied(System.nanoTime());
        }
{% else %}
{% endif %}
{% endcase %}
    }

    @Override
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
{% endcase %}
    public boolean keyPressed(
{% case minecraft_version %}
{% when "26.1.2" %}
            KeyEvent event
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
            int keyCode,
            int scanCode,
            int modifiers
{% endcase %}
    ) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
{% when "26.1.2" %}
        int keyCode = event.key();
        int scanCode = event.scancode();
        int modifiers = event.modifiers();
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        performanceTracker.inputReceived(System.nanoTime());
        try {
{% else %}
{% endif %}
{% endcase %}
        rememberInputEvent(String.format("keyPressed key=%d scan=%d modifiers=%s", keyCode, scanCode, modifierText(modifiers)));
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_119 and features.dev_explorer_editor %}
        if (splitCanvas != null) {
            if (handleCameraShortcut(keyCode, modifiers) || handleNumpadCameraPan(keyCode)) return true;
            if (Screen.isCopy(keyCode)) { copyCanvasTextToClipboard(); return true; }
            if (splitCanvas.keyPressed(keyCode, modifiers)) return true;
            // Never mutate the hidden inline cursor model for a split preview.
            return super.keyPressed(keyCode, scanCode, modifiers);
        }
{% endif %}
{% else %}
{% endif %}
{% endcase %}
        if (keyCode == GLFW.GLFW_KEY_F3) {
            diagnosticControlsVisible = !diagnosticControlsVisible;
            refreshDiagnosticControls();
            return true;
        }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% else %}
        if (isGrammarPanelFocused()) {
            return handleGrammarPanelKeyPressed(keyCode, modifiers);
        }
{% endif %}
{% when "26.1.2" %}
        if (isGrammarPanelFocused()) {
            return handleGrammarPanelKeyPressed(event);
        }
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
        if (isGrammarPanelFocused()) {
            return handleGrammarPanelKeyPressed(keyCode, modifiers);
        }
{% endcase %}
        if (keyCode == GLFW.GLFW_KEY_F1) {
            model().focusPreviousCursor((modifiers & GLFW.GLFW_MOD_SHIFT) != 0);
            rememberCursorPosition();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_F4) {
            model().focusNextCursor((modifiers & GLFW.GLFW_MOD_SHIFT) != 0);
            rememberCursorPosition();
            return true;
        }
        if (handleCameraShortcut(keyCode, modifiers)) {
            return true;
        }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
        if (Screen.isCopy(keyCode)) {
{% when "26.1.2" %}
        if (event.isCopy()) {
{% endcase %}
            copyCanvasTextToClipboard();
            return true;
        }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
        if (Screen.isPaste(keyCode)) {
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        if (Screen.isPaste(keyCode)) {
            if (openContext != null && openContext.readOnly()) {
                return true;
            }
{% else %}
        if (Screen.isPaste(keyCode)) {
{% endif %}
{% when "26.1.2" %}
        if (event.isPaste()) {
{% endcase %}
            pasteClipboardText();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_A && (modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor and features.dev_119 %}
            if (openContext != null) {
                // Read-only document selection is an exact source range, like a
                // pointer drag, not one editing cursor per glyph. The latter's
                // nearest-glyph expansion is inappropriate for source previews.
                String text = pointerCoordinateText();
                var selection = entireDocumentSelection(text);
                applyPointerSelection(pointerSelectionLayout(text), selection.anchor(), selection.active());
                return true;
            }
{% endif %}
{% else %}
{% endif %}
{% endcase %}
            model().ensureCursorClosestToEachGlyph();
            rememberCursorPosition();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_L && (modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
            model().ensureCursorClosestToEachGlyphOnActiveCursorLines(this.font.lineHeight);
            rememberCursorPosition();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_COMMA && (modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
            model().discardCursorsNotClosestToAnyGlyph();
            rememberCursorPosition();
            return true;
        }
        if (handleArrowAddCursorShortcut(keyCode, modifiers)) {
            return true;
        }
        if (handleNumpadCameraPan(keyCode)) {
            return true;
        }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor and features.dev_119 %}
        boolean extendNavigation = (modifiers & GLFW.GLFW_MOD_SHIFT) != 0;
        Optional<SFMTextDocumentSelection> navigationSelection = Optional.empty();
        if (openContext != null && model().cursors().size() == 1
                && (keyCode == GLFW.GLFW_KEY_LEFT || keyCode == GLFW.GLFW_KEY_RIGHT
                || keyCode == GLFW.GLFW_KEY_UP || keyCode == GLFW.GLFW_KEY_DOWN
                || keyCode == GLFW.GLFW_KEY_HOME || keyCode == GLFW.GLFW_KEY_END)) {
            var layout = pointerSelectionLayout(pointerCoordinateText());
            var position = layout.positionAtCanvas(model().cursorCanvasX(), model().cursorCanvasY());
            navigationSelection = Optional.of(currentExactDocumentSelectionPublication()
                    .flatMap(publication -> publication.selections().stream().filter(SFMTextDocumentSelection::primary).findFirst())
                    .orElse(new SFMTextDocumentSelection("pointer-primary", position, position, true)));
            var previous = navigationSelection.orElseThrow();
            if (!extendNavigation && !previous.collapsed()
                    && (modifiers & GLFW.GLFW_MOD_CONTROL) == 0
                    && (keyCode == GLFW.GLFW_KEY_LEFT || keyCode == GLFW.GLFW_KEY_RIGHT)) {
                var edge = keyCode == GLFW.GLFW_KEY_LEFT ? previous.orderedRange().start() : previous.orderedRange().end();
                applyPointerSelection(layout, edge, edge);
                return true;
            }
        }
{% endif %}
{% else %}
{% endif %}
{% endcase %}
        if (keyCode == GLFW.GLFW_KEY_LEFT) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                model().moveCursorLeftWord(this.font.lineHeight, this.font.width(" "));
            } else {
                model().moveCursorLeft(this.font.lineHeight, this.font.width(" "));
            }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            rememberCursorPosition();
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor and features.dev_119 %}
            rememberNavigationPosition(navigationSelection, extendNavigation);
{% else %}
            rememberCursorPosition();
{% endif %}
{% else %}
            rememberCursorPosition();
{% endif %}
{% endcase %}
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_RIGHT) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                model().moveCursorRightWord(this.font.lineHeight, this.font.width(" "));
            } else {
                model().moveCursorRight(this.font.width(" "));
            }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            rememberCursorPosition();
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor and features.dev_119 %}
            rememberNavigationPosition(navigationSelection, extendNavigation);
{% else %}
            rememberCursorPosition();
{% endif %}
{% else %}
            rememberCursorPosition();
{% endif %}
{% endcase %}
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_UP) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                model().moveCursorUpToGlyph(this.font.lineHeight);
            } else {
                model().moveCursorUp(this.font.lineHeight);
            }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            rememberCursorPosition();
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor and features.dev_119 %}
            rememberNavigationPosition(navigationSelection, extendNavigation);
{% else %}
            rememberCursorPosition();
{% endif %}
{% else %}
            rememberCursorPosition();
{% endif %}
{% endcase %}
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_DOWN) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                model().moveCursorDownToGlyph(this.font.lineHeight);
            } else {
                model().moveCursorDown(this.font.lineHeight);
            }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            rememberCursorPosition();
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor and features.dev_119 %}
            rememberNavigationPosition(navigationSelection, extendNavigation);
{% else %}
            rememberCursorPosition();
{% endif %}
{% else %}
            rememberCursorPosition();
{% endif %}
{% endcase %}
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_HOME) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                model().moveCursorToDocumentStart();
            } else {
                model().moveCursorToLineStart();
            }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            rememberCursorPosition();
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor and features.dev_119 %}
            rememberNavigationPosition(navigationSelection, extendNavigation);
{% else %}
            rememberCursorPosition();
{% endif %}
{% else %}
            rememberCursorPosition();
{% endif %}
{% endcase %}
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_END) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                model().moveCursorToDocumentEnd();
            } else {
                model().moveCursorToLineEnd();
            }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            rememberCursorPosition();
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor and features.dev_119 %}
            rememberNavigationPosition(navigationSelection, extendNavigation);
{% else %}
            rememberCursorPosition();
{% endif %}
{% else %}
            rememberCursorPosition();
{% endif %}
{% endcase %}
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_BACKSPACE && (modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            if (openContext != null && openContext.readOnly()) return true;
{% if features.dev_explorer_editor %}
            if (replaceExactSelectionText("", true)) return true;
{% endif %}
{% else %}
{% endif %}
{% endcase %}
            model().deleteLeftWord(this.font.lineHeight);
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            documentChanged();
{% else %}
{% endif %}
{% endcase %}
            rememberCursorPosition();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_DELETE && (modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            if (openContext != null && openContext.readOnly()) return true;
{% if features.dev_explorer_editor %}
            if (replaceExactSelectionText("", true)) return true;
{% endif %}
{% else %}
{% endif %}
{% endcase %}
            model().deleteRightWord(this.font.lineHeight);
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            documentChanged();
{% else %}
{% endif %}
{% endcase %}
            rememberCursorPosition();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_BACKSPACE) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            if (openContext != null && openContext.readOnly()) return true;
{% if features.dev_explorer_editor %}
            if (replaceExactSelectionText("", true)) return true;
{% endif %}
{% else %}
{% endif %}
{% endcase %}
            model().deleteLeft(this.font.lineHeight);
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            documentChanged();
{% else %}
{% endif %}
{% endcase %}
            rememberCursorPosition();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_DELETE) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            if (openContext != null && openContext.readOnly()) return true;
{% if features.dev_explorer_editor %}
            if (replaceExactSelectionText("", true)) return true;
{% endif %}
{% else %}
{% endif %}
{% endcase %}
            model().deleteNearestAndMoveRight(this.font.lineHeight);
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            documentChanged();
{% else %}
{% endif %}
{% endcase %}
            rememberCursorPosition();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_ENTER || keyCode == GLFW.GLFW_KEY_KP_ENTER) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            if (openContext != null && openContext.readOnly()) return true;
{% else %}
{% endif %}
{% endcase %}
            if ((modifiers & GLFW.GLFW_MOD_SHIFT) != 0) {
                saveDocumentAndClose();
            } else {
                insertLineBreak();
            }
            return true;
        }
{% case minecraft_version %}
{% when "26.1.2" %}
        return super.keyPressed(event);
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
        return super.keyPressed(keyCode, scanCode, modifiers);
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        return super.keyPressed(keyCode, scanCode, modifiers);
        } finally {
            performanceTracker.inputApplied(System.nanoTime());
        }
{% else %}
        return super.keyPressed(keyCode, scanCode, modifiers);
{% endif %}
{% endcase %}
    }

    @Override
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
{% endcase %}
    public boolean keyReleased(
{% case minecraft_version %}
{% when "26.1.2" %}
            KeyEvent event
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
            int keyCode,
            int scanCode,
            int modifiers
{% endcase %}
    ) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
{% when "26.1.2" %}
        int keyCode = event.key();
        int scanCode = event.scancode();
        int modifiers = event.modifiers();
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        performanceTracker.inputReceived(System.nanoTime());
        try {
{% else %}
{% endif %}
{% endcase %}
        rememberInputEvent(String.format("keyReleased key=%d scan=%d modifiers=%s", keyCode, scanCode, modifierText(modifiers)));
        if (isNumpadPanKey(keyCode)) {
            suppressNextNumpadPanChar = false;
        }
{% case minecraft_version %}
{% when "26.1.2" %}
        return super.keyReleased(event);
    }

    @MCVersionDependentBehaviour
    private boolean handleGrammarPanelKeyPressed(
            KeyEvent event
    ) {
        int keyCode = event.key();
        int modifiers = event.modifiers();
        if (keyCode == GLFW.GLFW_KEY_ENTER || keyCode == GLFW.GLFW_KEY_KP_ENTER) {
            if ((modifiers & GLFW.GLFW_MOD_SHIFT) != 0) {
                saveDocumentAndClose();
            }
            return true;
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        return super.keyReleased(keyCode, scanCode, modifiers);
        } finally {
            performanceTracker.inputApplied(System.nanoTime());
{% else %}
        return super.keyReleased(keyCode, scanCode, modifiers);
    }

    private boolean handleGrammarPanelKeyPressed(
            int keyCode,
            int modifiers
    ) {
        if (keyCode == GLFW.GLFW_KEY_ENTER || keyCode == GLFW.GLFW_KEY_KP_ENTER) {
            if ((modifiers & GLFW.GLFW_MOD_SHIFT) != 0) {
                saveDocumentAndClose();
            }
            return true;
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
        return super.keyReleased(keyCode, scanCode, modifiers);
    }

    private boolean handleGrammarPanelKeyPressed(
            int keyCode,
            int modifiers
    ) {
        if (keyCode == GLFW.GLFW_KEY_ENTER || keyCode == GLFW.GLFW_KEY_KP_ENTER) {
            if ((modifiers & GLFW.GLFW_MOD_SHIFT) != 0) {
                saveDocumentAndClose();
            }
            return true;
{% endcase %}
        }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% else %}
        if (keyCode == GLFW.GLFW_KEY_F1) {
            grammarModel.focusPreviousCursor((modifiers & GLFW.GLFW_MOD_SHIFT) != 0);
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_F4) {
            grammarModel.focusNextCursor((modifiers & GLFW.GLFW_MOD_SHIFT) != 0);
            return true;
        }
        if (handleGrammarCameraShortcut(keyCode, modifiers)) {
            return true;
        }
        if (Screen.isCopy(keyCode)) {
            copyGrammarTextToClipboard();
            return true;
        }
        if (Screen.isPaste(keyCode)) {
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_A && (modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
            grammarModel.ensureCursorClosestToEachGlyph();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_L && (modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
            grammarModel.ensureCursorClosestToEachGlyphOnActiveCursorLines(this.font.lineHeight);
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_COMMA && (modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
            grammarModel.discardCursorsNotClosestToAnyGlyph();
            return true;
        }
        if (handleGrammarArrowAddCursorShortcut(keyCode, modifiers)) {
            return true;
        }
        if (handleGrammarNumpadCameraPan(keyCode)) {
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_LEFT) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorLeftWord(this.font.lineHeight, this.font.width(" "));
            } else {
                grammarModel.moveCursorLeft(this.font.lineHeight, this.font.width(" "));
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_RIGHT) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorRightWord(this.font.lineHeight, this.font.width(" "));
            } else {
                grammarModel.moveCursorRight(this.font.width(" "));
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_UP) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorUpToGlyph(this.font.lineHeight);
            } else {
                grammarModel.moveCursorUp(this.font.lineHeight);
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_DOWN) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorDownToGlyph(this.font.lineHeight);
            } else {
                grammarModel.moveCursorDown(this.font.lineHeight);
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_HOME) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorToDocumentStart();
            } else {
                grammarModel.moveCursorToLineStart();
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_END) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorToDocumentEnd();
            } else {
                grammarModel.moveCursorToLineEnd();
            }
            return true;
        }
        return keyCode == GLFW.GLFW_KEY_BACKSPACE || keyCode == GLFW.GLFW_KEY_DELETE;
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
        if (keyCode == GLFW.GLFW_KEY_F1) {
            grammarModel.focusPreviousCursor((modifiers & GLFW.GLFW_MOD_SHIFT) != 0);
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_F4) {
            grammarModel.focusNextCursor((modifiers & GLFW.GLFW_MOD_SHIFT) != 0);
            return true;
        }
        if (handleGrammarCameraShortcut(keyCode, modifiers)) {
            return true;
        }
        if (Screen.isCopy(keyCode)) {
            copyGrammarTextToClipboard();
            return true;
        }
        if (Screen.isPaste(keyCode)) {
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_A && (modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
            grammarModel.ensureCursorClosestToEachGlyph();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_L && (modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
            grammarModel.ensureCursorClosestToEachGlyphOnActiveCursorLines(this.font.lineHeight);
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_COMMA && (modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
            grammarModel.discardCursorsNotClosestToAnyGlyph();
            return true;
        }
        if (handleGrammarArrowAddCursorShortcut(keyCode, modifiers)) {
            return true;
        }
        if (handleGrammarNumpadCameraPan(keyCode)) {
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_LEFT) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorLeftWord(this.font.lineHeight, this.font.width(" "));
            } else {
                grammarModel.moveCursorLeft(this.font.lineHeight, this.font.width(" "));
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_RIGHT) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorRightWord(this.font.lineHeight, this.font.width(" "));
            } else {
                grammarModel.moveCursorRight(this.font.width(" "));
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_UP) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorUpToGlyph(this.font.lineHeight);
            } else {
                grammarModel.moveCursorUp(this.font.lineHeight);
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_DOWN) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorDownToGlyph(this.font.lineHeight);
            } else {
                grammarModel.moveCursorDown(this.font.lineHeight);
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_HOME) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorToDocumentStart();
            } else {
                grammarModel.moveCursorToLineStart();
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_END) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorToDocumentEnd();
            } else {
                grammarModel.moveCursorToLineEnd();
            }
            return true;
        }
        return keyCode == GLFW.GLFW_KEY_BACKSPACE || keyCode == GLFW.GLFW_KEY_DELETE;
{% when "26.1.2" %}
        if (keyCode == GLFW.GLFW_KEY_F1) {
            grammarModel.focusPreviousCursor((modifiers & GLFW.GLFW_MOD_SHIFT) != 0);
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_F4) {
            grammarModel.focusNextCursor((modifiers & GLFW.GLFW_MOD_SHIFT) != 0);
            return true;
        }
        if (handleGrammarCameraShortcut(keyCode, modifiers)) {
            return true;
        }
        if (event.isCopy()) {
            copyGrammarTextToClipboard();
            return true;
        }
        if (event.isPaste()) {
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_A && (modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
            grammarModel.ensureCursorClosestToEachGlyph();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_L && (modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
            grammarModel.ensureCursorClosestToEachGlyphOnActiveCursorLines(this.font.lineHeight);
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_COMMA && (modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
            grammarModel.discardCursorsNotClosestToAnyGlyph();
            return true;
        }
        if (handleGrammarArrowAddCursorShortcut(keyCode, modifiers)) {
            return true;
        }
        if (handleGrammarNumpadCameraPan(keyCode)) {
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_LEFT) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorLeftWord(this.font.lineHeight, this.font.width(" "));
            } else {
                grammarModel.moveCursorLeft(this.font.lineHeight, this.font.width(" "));
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_RIGHT) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorRightWord(this.font.lineHeight, this.font.width(" "));
            } else {
                grammarModel.moveCursorRight(this.font.width(" "));
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_UP) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorUpToGlyph(this.font.lineHeight);
            } else {
                grammarModel.moveCursorUp(this.font.lineHeight);
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_DOWN) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorDownToGlyph(this.font.lineHeight);
            } else {
                grammarModel.moveCursorDown(this.font.lineHeight);
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_HOME) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorToDocumentStart();
            } else {
                grammarModel.moveCursorToLineStart();
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_END) {
            if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
                grammarModel.moveCursorToDocumentEnd();
            } else {
                grammarModel.moveCursorToLineEnd();
            }
            return true;
        }
        return keyCode == GLFW.GLFW_KEY_BACKSPACE || keyCode == GLFW.GLFW_KEY_DELETE;
{% endcase %}
    }

    private boolean handleNumpadCameraPan(int keyCode) {
        double x = 0.0D;
        double y = 0.0D;
        switch (keyCode) {
            case GLFW.GLFW_KEY_KP_7 -> {
                x = -1.0D;
                y = -1.0D;
            }
            case GLFW.GLFW_KEY_KP_8 -> y = -1.0D;
            case GLFW.GLFW_KEY_KP_9 -> {
                x = 1.0D;
                y = -1.0D;
            }
            case GLFW.GLFW_KEY_KP_4 -> x = -1.0D;
            case GLFW.GLFW_KEY_KP_6 -> x = 1.0D;
            case GLFW.GLFW_KEY_KP_1 -> {
                x = -1.0D;
                y = 1.0D;
            }
            case GLFW.GLFW_KEY_KP_2 -> y = 1.0D;
            case GLFW.GLFW_KEY_KP_3 -> {
                x = 1.0D;
                y = 1.0D;
            }
            default -> {
                return false;
            }
        }
        panCamera(x * KEYBOARD_PAN_SCREEN_PIXELS, y * KEYBOARD_PAN_SCREEN_PIXELS);
        suppressNextNumpadPanChar = true;
        return true;
    }

    private boolean isNumpadPanKey(int keyCode) {
        return keyCode == GLFW.GLFW_KEY_KP_1
               || keyCode == GLFW.GLFW_KEY_KP_2
               || keyCode == GLFW.GLFW_KEY_KP_3
               || keyCode == GLFW.GLFW_KEY_KP_4
               || keyCode == GLFW.GLFW_KEY_KP_6
               || keyCode == GLFW.GLFW_KEY_KP_7
               || keyCode == GLFW.GLFW_KEY_KP_8
               || keyCode == GLFW.GLFW_KEY_KP_9;
    }

    private boolean handleCameraShortcut(
            int keyCode,
            int modifiers
    ) {
        if ((modifiers & GLFW.GLFW_MOD_CONTROL) == 0) {
            return false;
        }
        if ((modifiers & GLFW.GLFW_MOD_SHIFT) != 0 && (keyCode == GLFW.GLFW_KEY_9 || keyCode == GLFW.GLFW_KEY_KP_9)) {
            fitCanvasContentToScreen();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_0 || keyCode == GLFW.GLFW_KEY_KP_0) {
            resetZoomLevel();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_EQUAL || keyCode == GLFW.GLFW_KEY_KP_ADD) {
            zoomAtScreenCenter(ZOOM_STEP);
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_MINUS || keyCode == GLFW.GLFW_KEY_KP_SUBTRACT) {
            zoomAtScreenCenter(1.0D / ZOOM_STEP);
            return true;
        }
        return false;
    }

{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% else %}
    private boolean handleGrammarNumpadCameraPan(int keyCode) {
        double x = 0.0D;
        double y = 0.0D;
        switch (keyCode) {
            case GLFW.GLFW_KEY_KP_7 -> {
                x = -1.0D;
                y = -1.0D;
            }
            case GLFW.GLFW_KEY_KP_8 -> y = -1.0D;
            case GLFW.GLFW_KEY_KP_9 -> {
                x = 1.0D;
                y = -1.0D;
            }
            case GLFW.GLFW_KEY_KP_4 -> x = -1.0D;
            case GLFW.GLFW_KEY_KP_6 -> x = 1.0D;
            case GLFW.GLFW_KEY_KP_1 -> {
                x = -1.0D;
                y = 1.0D;
            }
            case GLFW.GLFW_KEY_KP_2 -> y = 1.0D;
            case GLFW.GLFW_KEY_KP_3 -> {
                x = 1.0D;
                y = 1.0D;
            }
            default -> {
                return false;
            }
        }
        grammarPanCamera(x * KEYBOARD_PAN_SCREEN_PIXELS, y * KEYBOARD_PAN_SCREEN_PIXELS);
        suppressNextNumpadPanChar = true;
        return true;
    }

{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
    private boolean handleGrammarNumpadCameraPan(int keyCode) {
        double x = 0.0D;
        double y = 0.0D;
        switch (keyCode) {
            case GLFW.GLFW_KEY_KP_7 -> {
                x = -1.0D;
                y = -1.0D;
            }
            case GLFW.GLFW_KEY_KP_8 -> y = -1.0D;
            case GLFW.GLFW_KEY_KP_9 -> {
                x = 1.0D;
                y = -1.0D;
            }
            case GLFW.GLFW_KEY_KP_4 -> x = -1.0D;
            case GLFW.GLFW_KEY_KP_6 -> x = 1.0D;
            case GLFW.GLFW_KEY_KP_1 -> {
                x = -1.0D;
                y = 1.0D;
            }
            case GLFW.GLFW_KEY_KP_2 -> y = 1.0D;
            case GLFW.GLFW_KEY_KP_3 -> {
                x = 1.0D;
                y = 1.0D;
            }
            default -> {
                return false;
            }
        }
        grammarPanCamera(x * KEYBOARD_PAN_SCREEN_PIXELS, y * KEYBOARD_PAN_SCREEN_PIXELS);
        suppressNextNumpadPanChar = true;
        return true;
    }

{% endcase %}
    private boolean handleArrowAddCursorShortcut(
            int keyCode,
            int modifiers
    ) {
        if ((modifiers & GLFW.GLFW_MOD_ALT) == 0) {
            return false;
        }
        boolean wordTarget = (modifiers & GLFW.GLFW_MOD_CONTROL) != 0;
        int lineHeight = this.font.lineHeight;
        int spaceWidth = this.font.width(" ");
        if (keyCode == GLFW.GLFW_KEY_LEFT) {
            if (wordTarget) {
                model().addCursorLeftWord(lineHeight, spaceWidth);
            } else {
                model().addCursor(model().cursorCanvasX() - spaceWidth, model().cursorCanvasY());
            }
            rememberCursorPosition();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_RIGHT) {
            if (wordTarget) {
                model().addCursorRightWord(lineHeight, spaceWidth);
            } else {
                model().addCursor(model().cursorCanvasX() + spaceWidth, model().cursorCanvasY());
            }
            rememberCursorPosition();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_UP) {
            if (wordTarget) {
                model().addCursorUpToGlyph(lineHeight);
            } else {
                model().addCursor(model().cursorCanvasX(), model().cursorCanvasY() - lineHeight);
            }
            rememberCursorPosition();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_DOWN) {
            if (wordTarget) {
                model().addCursorDownToGlyph(lineHeight);
            } else {
                model().addCursor(model().cursorCanvasX(), model().cursorCanvasY() + lineHeight);
            }
            rememberCursorPosition();
            return true;
        }
        return false;
    }

{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% else %}
    private boolean handleGrammarCameraShortcut(
            int keyCode,
            int modifiers
    ) {
        if ((modifiers & GLFW.GLFW_MOD_CONTROL) == 0) {
            return false;
        }
        if ((modifiers & GLFW.GLFW_MOD_SHIFT) != 0 && (keyCode == GLFW.GLFW_KEY_9 || keyCode == GLFW.GLFW_KEY_KP_9)) {
            fitGrammarContentToPanel();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_0 || keyCode == GLFW.GLFW_KEY_KP_0) {
            grammarZoom = 1.0D;
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_EQUAL || keyCode == GLFW.GLFW_KEY_KP_ADD) {
            grammarZoomAtPanelCenter(ZOOM_STEP);
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_MINUS || keyCode == GLFW.GLFW_KEY_KP_SUBTRACT) {
            grammarZoomAtPanelCenter(1.0D / ZOOM_STEP);
            return true;
        }
        return false;
    }

    private boolean handleGrammarArrowAddCursorShortcut(
            int keyCode,
            int modifiers
    ) {
        if ((modifiers & GLFW.GLFW_MOD_ALT) == 0) {
            return false;
        }
        boolean wordTarget = (modifiers & GLFW.GLFW_MOD_CONTROL) != 0;
        int lineHeight = this.font.lineHeight;
        int spaceWidth = this.font.width(" ");
        if (keyCode == GLFW.GLFW_KEY_LEFT) {
            if (wordTarget) {
                grammarModel.addCursorLeftWord(lineHeight, spaceWidth);
            } else {
                grammarModel.addCursor(grammarModel.cursorCanvasX() - spaceWidth, grammarModel.cursorCanvasY());
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_RIGHT) {
            if (wordTarget) {
                grammarModel.addCursorRightWord(lineHeight, spaceWidth);
            } else {
                grammarModel.addCursor(grammarModel.cursorCanvasX() + spaceWidth, grammarModel.cursorCanvasY());
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_UP) {
            if (wordTarget) {
                grammarModel.addCursorUpToGlyph(lineHeight);
            } else {
                grammarModel.addCursor(grammarModel.cursorCanvasX(), grammarModel.cursorCanvasY() - lineHeight);
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_DOWN) {
            if (wordTarget) {
                grammarModel.addCursorDownToGlyph(lineHeight);
            } else {
                grammarModel.addCursor(grammarModel.cursorCanvasX(), grammarModel.cursorCanvasY() + lineHeight);
            }
            return true;
        }
        return false;
    }

{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
    private boolean handleGrammarCameraShortcut(
            int keyCode,
            int modifiers
    ) {
        if ((modifiers & GLFW.GLFW_MOD_CONTROL) == 0) {
            return false;
        }
        if ((modifiers & GLFW.GLFW_MOD_SHIFT) != 0 && (keyCode == GLFW.GLFW_KEY_9 || keyCode == GLFW.GLFW_KEY_KP_9)) {
            fitGrammarContentToPanel();
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_0 || keyCode == GLFW.GLFW_KEY_KP_0) {
            grammarZoom = 1.0D;
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_EQUAL || keyCode == GLFW.GLFW_KEY_KP_ADD) {
            grammarZoomAtPanelCenter(ZOOM_STEP);
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_MINUS || keyCode == GLFW.GLFW_KEY_KP_SUBTRACT) {
            grammarZoomAtPanelCenter(1.0D / ZOOM_STEP);
            return true;
        }
        return false;
    }

    private boolean handleGrammarArrowAddCursorShortcut(
            int keyCode,
            int modifiers
    ) {
        if ((modifiers & GLFW.GLFW_MOD_ALT) == 0) {
            return false;
        }
        boolean wordTarget = (modifiers & GLFW.GLFW_MOD_CONTROL) != 0;
        int lineHeight = this.font.lineHeight;
        int spaceWidth = this.font.width(" ");
        if (keyCode == GLFW.GLFW_KEY_LEFT) {
            if (wordTarget) {
                grammarModel.addCursorLeftWord(lineHeight, spaceWidth);
            } else {
                grammarModel.addCursor(grammarModel.cursorCanvasX() - spaceWidth, grammarModel.cursorCanvasY());
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_RIGHT) {
            if (wordTarget) {
                grammarModel.addCursorRightWord(lineHeight, spaceWidth);
            } else {
                grammarModel.addCursor(grammarModel.cursorCanvasX() + spaceWidth, grammarModel.cursorCanvasY());
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_UP) {
            if (wordTarget) {
                grammarModel.addCursorUpToGlyph(lineHeight);
            } else {
                grammarModel.addCursor(grammarModel.cursorCanvasX(), grammarModel.cursorCanvasY() - lineHeight);
            }
            return true;
        }
        if (keyCode == GLFW.GLFW_KEY_DOWN) {
            if (wordTarget) {
                grammarModel.addCursorDownToGlyph(lineHeight);
            } else {
                grammarModel.addCursor(grammarModel.cursorCanvasX(), grammarModel.cursorCanvasY() + lineHeight);
            }
            return true;
        }
        return false;
    }

{% endcase %}
    private void zoomAtScreenCenter(double scaleFactor) {
        double focusX = screenToCanvasX(this.width / 2.0D);
        double focusY = screenToCanvasY(this.height / 2.0D);
        zoom = Mth.clamp(zoom * scaleFactor, MIN_ZOOM, MAX_ZOOM);
        cameraX = focusX;
        cameraY = focusY;
    }

    private void resetZoomLevel() {
        zoom = 1.0D;
    }

    private void panCamera(
            double screenDeltaX,
            double screenDeltaY
    ) {
        cameraX += screenDeltaX / zoom;
        cameraY += screenDeltaY / zoom;
    }

    private void fitCanvasContentToScreen() {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        if (model().glyphs().isEmpty()) {
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_119 and features.dev_explorer_editor %}
        if (splitCanvas != null) {
            fitSplitCanvas();
            return;
        }
{% endif %}
{% if features.dev_explorer_editor %}
        Optional<SFMDrawCanvasDocumentIndex.ContentBounds> indexedBounds = model()
                .documentIndex(this.font.width(" "), this.font.lineHeight)
{% else %}
        Optional<SFMDrawCanvasDocumentIndex.ContentBounds> indexedBounds = SFMDrawCanvasDocumentIndex.build(model().glyphs(), this.font.width(" "), this.font.lineHeight)
{% endif %}
                .bounds();
        if (indexedBounds.isEmpty()) {
{% else %}
        if (model().glyphs().isEmpty()) {
{% endif %}
{% endcase %}
            resetZoomLevel();
            return;
        }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}

        double left = Double.POSITIVE_INFINITY;
        double top = Double.POSITIVE_INFINITY;
        double right = Double.NEGATIVE_INFINITY;
        double bottom = Double.NEGATIVE_INFINITY;
        for (SFMDrawCanvasModel.CanvasGlyph glyph : model().glyphs()) {
            left = Math.min(left, glyph.x());
            top = Math.min(top, glyph.y());
            right = Math.max(right, glyph.x() + glyph.width());
            bottom = Math.max(bottom, glyph.y() + this.font.lineHeight);
        }
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        SFMDrawCanvasDocumentIndex.ContentBounds contentBounds = indexedBounds.orElseThrow();
        double left = contentBounds.left();
        double top = contentBounds.top();
        double right = contentBounds.right();
        double bottom = contentBounds.bottom();
{% else %}

        double left = Double.POSITIVE_INFINITY;
        double top = Double.POSITIVE_INFINITY;
        double right = Double.NEGATIVE_INFINITY;
        double bottom = Double.NEGATIVE_INFINITY;
        for (SFMDrawCanvasModel.CanvasGlyph glyph : model().glyphs()) {
            left = Math.min(left, glyph.x());
            top = Math.min(top, glyph.y());
            right = Math.max(right, glyph.x() + glyph.width());
            bottom = Math.max(bottom, glyph.y() + this.font.lineHeight);
        }
{% endif %}
{% endcase %}

        double contentWidth = Math.max(1.0D, right - left);
        double contentHeight = Math.max(1.0D, bottom - top);
        double availableWidth = Math.max(1.0D, this.width - FIT_CONTENT_MARGIN * 2.0D);
        double availableHeight = Math.max(1.0D, this.height - FIT_CONTENT_MARGIN * 2.0D);
        zoom = Mth.clamp(Math.min(availableWidth / contentWidth, availableHeight / contentHeight), MIN_ZOOM, MAX_ZOOM);
        cameraX = (left + right) / 2.0D;
        cameraY = (top + bottom) / 2.0D;
    }

    private void addDiagnosticButton(
            int x,
            int y,
            ToggleReader reader,
            ToggleWriter writer,
            String label
    ) {
        Button button = new SFMButtonBuilder()
                .setPosition(x, y)
                .setSize(104, 20)
                .setText(diagnosticButtonLabel(label, reader.get()))
                .setOnPress(pressed -> {
                    writer.set(!reader.get());
                    refreshDiagnosticControls();
                })
                .build();
        diagnosticButtons.add(button);
        this.addRenderableWidget(button);
    }

    private void refreshDiagnosticControls() {
        for (Button button : diagnosticButtons) {
            button.visible = diagnosticControlsVisible;
            button.active = diagnosticControlsVisible;
        }
        if (diagnosticButtons.size() >= 2) {
            diagnosticButtons.get(0).setMessage(diagnosticButtonLabel("Coords", showCrosshairCoordinates));
            diagnosticButtons.get(1).setMessage(diagnosticButtonLabel("Glyph Bounds", showGlyphBoundingBoxes));
        }
        if (diagnosticButtons.size() >= 3) {
            diagnosticButtons.get(2).setMessage(diagnosticButtonLabel("Cursor Trail", showCursorTrail));
        }
        if (diagnosticButtons.size() >= 4) {
            diagnosticButtons.get(3).setMessage(diagnosticButtonLabel("Grid", showGrid));
        }
        if (showCursorTrail && cursorTrail.isEmpty()) {
            rememberCursorPosition();
        }
        if (diagnosticButtons.size() >= 5) {
            diagnosticButtons.get(4).setMessage(diagnosticButtonLabel("Hide Selection", hideSelection));
        }
    }

    private Component diagnosticButtonLabel(
            String label,
            boolean enabled
    ) {
        return Component.literal((enabled ? "[x] " : "[ ] ") + label);
    }

    private SFMDrawCanvasModel model() {
        if (model == null) {
            model = new SFMDrawCanvasModel();
        }
        return model;
    }

    private void loadInitialContent() {
        if (initialContentLoaded || openContext == null) {
            return;
        }
        initialContentLoaded = true;
        model = new SFMDrawCanvasModel();
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        long loadStartedNanos = System.nanoTime();
        model.replaceText(openContext.initialValue(), this.font::width, this.font.lineHeight);
{% if features.dev_explorer_editor %}
        baselineExactText = openContext.initialValue();
{% endif %}
        performanceTracker.coldLoad(System.nanoTime() - loadStartedNanos);
{% if features.dev_explorer_editor %}
        initialCanvasProjectionText = model.projectedText(this.font.width(" "), this.font.lineHeight);
{% endif %}
{% else %}
        model.typeText(openContext.initialValue(), this.font::width, this.font.lineHeight);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        model.typeText(openContext.initialValue(), this.font::width, this.font.lineHeight);
{% endcase %}
        model.moveCursorToDocumentStart();
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
    }
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        documentGeneration = incrementGeneration(documentGeneration);
        refreshLocalSyntaxColours();
        contextGeneration = incrementGeneration(contextGeneration);
    }

    /** Positions and visibly marks an exact UTF-8 witnessed source range. */
{% if features.dev_explorer_editor %}
    public void openAtTextRange(SFMTextDocumentRange range) {
        Objects.requireNonNull(range, "range");
        if (openContext == null) throw new IllegalStateException("A standalone canvas has no text document");
        loadInitialContent();
        range.validateAgainst(openContext.initialValue());
        long geometryStartedNanos = System.nanoTime();
        CanvasTextPoint point = canvasPoint(openContext.initialValue(), range.start());
        model().setCursor(point.x(), point.y());
        // A review/navigation target is also an exact directional selection.
        // Keep the active edge at the visible cursor so context actions retain
        // the complete pinned range without inventing a second selection store.
        List<SFMTextDocumentSelection> selections = List.of(new SFMTextDocumentSelection(
                "open-target",
                range.end(),
                range.start(),
                true
        ));
        publishExactDocumentSelections(openContext.initialValue(), selections);
        SFMNavigationFramingPolicy.Result framing = frameDestination(openContext.initialValue(), range);
        cameraX = framing.camera().x();
        cameraY = framing.camera().y();
        navigationFramingObservation = Optional.of(framing.observation());
        cameraInitialized = true;
        cameraViewportWidth = this.width;
        cameraViewportHeight = this.height;
        performanceTracker.openTargetGeometry(System.nanoTime() - geometryStartedNanos);
        rememberCursorPosition();
    }
{% endif %}

    /** Latest machine-readable decision made while revealing a navigation destination. */
{% if features.dev_explorer_editor %}
    public Optional<SFMSpatialSemanticContract.FramingObservation> navigationFramingObservation() {
        return navigationFramingObservation;
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private SFMNavigationFramingPolicy.Result frameDestination(String text, SFMTextDocumentRange range) {
{% if features.dev_explorer_editor %}
        SFMDrawCanvasDocumentIndex index = model().documentIndex(this.font.width(" "), this.font.lineHeight);
{% else %}
        SFMDrawCanvasDocumentIndex index = SFMDrawCanvasDocumentIndex.build(model().glyphs(), this.font.width(" "), this.font.lineHeight);
{% endif %}
        int lineCount = documentLineCount(text);
        double documentRight = index.bounds().map(SFMDrawCanvasDocumentIndex.ContentBounds::right).orElse(0.0D);
        var documentBounds = new SFMSpatialSemanticContract.Rectangle(
                0.0D,
                0.0D,
                Math.max(0.0D, documentRight),
                Math.max(this.font.lineHeight, (double) lineCount * this.font.lineHeight)
        );
        String targetLine = lineText(text, range.start().line());
        var lineBounds = new SFMSpatialSemanticContract.Rectangle(
                0.0D,
                (double) range.start().line() * this.font.lineHeight,
                Math.max(0.0D, this.font.width(targetLine)),
                (double) (range.start().line() + 1) * this.font.lineHeight
        );
        var destinationBounds = canvasBounds(text, range);
        SFMTextDocumentSnapshot snapshot = openContext.documentSnapshot()
                .orElseGet(() -> SFMTextDocumentSnapshot.literal(text));
        String address = snapshot.path().map(path -> path.canonical()).orElse("editor://text-editor-v3");
        String hash = snapshot.sha256().orElseGet(() -> SFMContextTextCoordinates.sha256(text));
        return SFMNavigationFramingPolicy.choose(new SFMNavigationFramingPolicy.Request(
                "sfm:text-editor-v3",
                address,
                hash,
                "utf8:" + range.start().byteOffset() + ".." + range.end().byteOffset(),
                "start",
                documentBounds,
                lineBounds,
                destinationBounds,
                Math.max(1, this.width),
                Math.max(1, this.height),
                DEFAULT_ORIGIN_MARGIN,
                new SFMSpatialSemanticContract.Camera(cameraX, cameraY, zoom)
        ));
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private SFMSpatialSemanticContract.Rectangle canvasBounds(String text, SFMTextDocumentRange range) {
        double left = Double.POSITIVE_INFINITY;
        double top = Double.POSITIVE_INFINITY;
        double right = Double.NEGATIVE_INFINITY;
        double bottom = Double.NEGATIVE_INFINITY;
        for (int line = range.start().line(); line <= range.end().line(); line++) {
            String value = lineText(text, line);
            int codePoints = value.codePointCount(0, value.length());
            int startColumn = line == range.start().line() ? range.start().column() : 0;
            int endColumn = line == range.end().line() ? range.end().column() : codePoints;
            int startIndex = value.offsetByCodePoints(0, Math.min(startColumn, codePoints));
            int endIndex = value.offsetByCodePoints(0, Math.min(endColumn, codePoints));
            double rowLeft = this.font.width(value.substring(0, startIndex));
            double rowRight = this.font.width(value.substring(0, endIndex));
            double rowTop = (double) line * this.font.lineHeight;
            left = Math.min(left, rowLeft);
            top = Math.min(top, rowTop);
            right = Math.max(right, Math.max(rowLeft, rowRight));
            bottom = Math.max(bottom, rowTop + this.font.lineHeight);
        }
        if (!Double.isFinite(left)) {
            CanvasTextPoint point = canvasPoint(text, range.start());
            left = point.x();
            top = point.y();
            right = point.x();
            bottom = point.y() + this.font.lineHeight;
        }
        return new SFMSpatialSemanticContract.Rectangle(left, top, right, bottom);
    }
{% endif %}

    private static int documentLineCount(String text) {
        int lines = 1;
        for (int index = 0; index < text.length(); index++) {
            char value = text.charAt(index);
            if (value == '\r') {
                if (index + 1 < text.length() && text.charAt(index + 1) == '\n') index++;
                lines++;
            } else if (value == '\n') {
                lines++;
            }
        }
        return lines;
    }

    /** Captures exact current text plus immutable 2D cursor projections for one panel origin. */
{% if features.dev_explorer_editor %}
    public SFMContextDocumentProjection captureContextProjection(
            String editorId,
            SFMTextDocumentSnapshot baseline,
            boolean readOnly
    ) {
        long captureStartedNanos = System.nanoTime();
{% if features.dev_119 and features.dev_explorer_editor %}
        if (splitCanvas != null) return splitCanvas.projection(editorId);
{% endif %}
        Objects.requireNonNull(baseline, "baseline");
        loadInitialContent();
{% if features.dev_explorer_editor %}
        SFMDrawCanvasDocumentIndex documentIndex = model().documentIndex(this.font.width(" "), this.font.lineHeight);
{% else %}
        SFMDrawCanvasDocumentIndex documentIndex = SFMDrawCanvasDocumentIndex.build(model().glyphs(), this.font.width(" "), this.font.lineHeight);
{% endif %}
        SFMDrawCanvasSyntaxHighlightingHelper.CanvasDocumentProjection canvas = documentIndex.projection();
        String currentText = pointerCoordinateText();
        boolean dirty = !currentText.equals(baselineExactText);
        List<SFMContextCursorProjection> cursors = new ArrayList<>();
        List<SFMDrawCanvasModel.CanvasCursor> currentCursors = List.copyOf(model().cursors());
        for (int index = 0; index < currentCursors.size(); index++) {
            SFMDrawCanvasModel.CanvasCursor cursor = currentCursors.get(index);
            cursors.add(new SFMContextCursorProjection(
                    "cursor-" + index,
                    new SFMContextPosition.Canvas(
                            cursor.x(),
                            cursor.y(),
                            contextTextPosition(cursor, documentIndex, currentText)
                    ),
                    index == model().focusedCursorIndex(),
                    cursor.active()
            ));
        }
        List<ca.teamdman.sfm.client.context.SFMContextSelectionProjection> selections =
                currentExactDocumentSelectionPublication().stream()
                        .flatMap(publication -> publication.selections().stream()
                                .map(selection -> rebaseSelection(
                                        publication.coordinateText(),
                                        currentText,
                                        selection))
                                .flatMap(Optional::stream))
                        .map(selection -> new ca.teamdman.sfm.client.context.SFMContextSelectionProjection(
                                selection.id(),
                                List.of(selection.orderedRange()),
                                selection.primary(),
                                List.of(selection)
                        ))
                        .toList();
        SFMContextDocumentProjection captured = SFMContextDocumentProjection.capture(
                editorId,
                baseline,
                currentText,
                dirty,
                readOnly,
                cursors,
                selections
        );
        performanceTracker.contextCapture(System.nanoTime() - captureStartedNanos);
        return captured;
    }
{% endif %}

    /**
     * Re-expresses one exact directional selection in the contextual text's
     * coordinate space. The canvas may normalize line endings or expose a
     * synthetic terminal visual row while an unchanged document projection
     * deliberately retains the resolver's immutable baseline bytes.
     *
     * <p>EOF maps to EOF explicitly. Other positions preserve semantic
     * line/Unicode-scalar coordinates. An incompatible position is omitted
     * instead of clipping an arbitrary byte offset or crashing input.</p>
     */
{% if features.dev_explorer_editor %}
    static Optional<SFMTextDocumentSelection> rebaseSelection(
            String coordinateText,
            String contextualText,
            SFMTextDocumentSelection selection
    ) {
        Objects.requireNonNull(coordinateText, "coordinateText");
        Objects.requireNonNull(contextualText, "contextualText");
        Objects.requireNonNull(selection, "selection");
        try {
            selection.validateAgainst(coordinateText);
            SFMTextDocumentPosition anchor = rebasePosition(
                    coordinateText,
                    contextualText,
                    selection.anchor());
            SFMTextDocumentPosition active = rebasePosition(
                    coordinateText,
                    contextualText,
                    selection.active());
            return Optional.of(new SFMTextDocumentSelection(
                    selection.id(), anchor, active, selection.primary()));
        } catch (IllegalArgumentException incompatibleCoordinateSpace) {
            return Optional.empty();
        }
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private static SFMTextDocumentPosition rebasePosition(
            String coordinateText,
            String contextualText,
            SFMTextDocumentPosition position
    ) {
        int coordinateBytes = coordinateText.getBytes(java.nio.charset.StandardCharsets.UTF_8).length;
        if (position.byteOffset() == coordinateBytes) {
            return SFMContextTextCoordinates.atUtf16Offset(contextualText, contextualText.length());
        }
        return SFMContextTextCoordinates.atLineColumn(
                contextualText,
                position.line(),
                position.column());
    }
{% endif %}

    public long contextGeneration() {
        return contextGeneration;
    }

    public long documentGeneration() {
        return documentGeneration;
    }

    /** Immutable evidence for one exact painted canvas/layout generation. */
{% if features.dev_explorer_editor %}
    public SpatialLayoutSnapshot captureSpatialLayout() {
        loadInitialContent();
{% if features.dev_explorer_editor %}
        SFMDrawCanvasDocumentIndex index = model().documentIndex(this.font.width(" "), this.font.lineHeight);
{% else %}
        SFMDrawCanvasDocumentIndex index = SFMDrawCanvasDocumentIndex.build(model().glyphs(), this.font.width(" "), this.font.lineHeight);
{% endif %}
        long generation = model().contentRevision();
        StringBuilder fingerprintInput = new StringBuilder(index.projection().text())
                .append('\u0000').append(generation)
                .append('\u0000').append(this.font.lineHeight)
                .append('\u0000').append(this.width).append('x').append(this.height)
                .append('\u0000').append(cameraX).append(',').append(cameraY).append(',').append(zoom);
        for (SFMDrawCanvasModel.CanvasGlyph glyph : index.orderedGlyphs()) {
            fingerprintInput.append('\u0000')
                    .append(glyph.x()).append(',')
                    .append(glyph.y()).append(',')
                    .append(glyph.width()).append(':')
                    .append(glyph.text());
        }
        return new SpatialLayoutSnapshot(
                index,
                this.font.lineHeight,
                generation,
{% if features.dev_119 %}
                ca.teamdman.sfm.client.symbol.SFMDefinitionRequest.sha256(fingerprintInput.toString()),
{% else %}
                SFMContextTextCoordinates.sha256(fingerprintInput.toString()),
{% endif %}
                this.width,
                this.height,
                new SFMSpatialSemanticContract.Camera(cameraX, cameraY, zoom)
        );
    }
{% endif %}

{% if features.dev_119 and features.dev_explorer_editor %}
    public SFMContextDocumentProjection captureContextProjectionAt(
            String editorId,
            SFMTextDocumentSnapshot baseline,
            boolean readOnly,
            SymbolHit hit
    ) {
        long captureStartedNanos = System.nanoTime();
        Objects.requireNonNull(hit, "hit");
        Objects.requireNonNull(baseline, "baseline");
        loadInitialContent();
{% if features.dev_explorer_editor %}
        SFMDrawCanvasDocumentIndex index = model().documentIndex(this.font.width(" "), this.font.lineHeight);
{% else %}
        SFMDrawCanvasDocumentIndex index = SFMDrawCanvasDocumentIndex.build(model().glyphs(), this.font.width(" "), this.font.lineHeight);
{% endif %}
        SFMDrawCanvasSyntaxHighlightingHelper.CanvasDocumentProjection canvas = index.projection();
        String projectedText = canvas.text();
        String currentText = pointerCoordinateText();
        boolean dirty = !currentText.equals(baselineExactText);
        SFMDrawCanvasModel.CanvasGlyph glyph = index.orderedGlyphs().get(hit.glyphOrdinal());
        int projectedOffset = index.utf16OffsetOf(glyph)
                .orElse(Math.min(hit.navigationUtf16Offset(), projectedText.length()));
        Optional<SFMTextDocumentPosition> position = contextPositionAtProjectedUtf16Offset(
                projectedText,
                currentText,
                projectedOffset
        );
        SFMContextDocumentProjection captured = SFMContextDocumentProjection.capture(
                editorId,
                baseline,
                currentText,
                dirty,
                readOnly,
                List.of(new SFMContextCursorProjection(
                        "hover-cursor",
                        new SFMContextPosition.Canvas(glyph.x(), glyph.y(), position),
                        true,
                        true
                )),
                List.of()
        );
        performanceTracker.contextCapture(System.nanoTime() - captureStartedNanos);
        return captured;
    }
{% endif %}

    /**
     * Maps the canvas's normalized-LF projection into the exact baseline text.
     * Offsets are not interchangeable because the baseline may retain CRLF;
     * line plus Unicode-scalar column is the shared logical coordinate space.
     */
{% if features.dev_explorer_editor %}
    static Optional<SFMTextDocumentPosition> contextPositionAtProjectedUtf16Offset(
            String projectedText,
            String currentText,
            int projectedOffset
    ) {
        Objects.requireNonNull(projectedText, "projectedText");
        Objects.requireNonNull(currentText, "currentText");
        try {
            SFMTextDocumentPosition projected = SFMContextTextCoordinates.atUtf16Offset(
                    projectedText,
                    projectedOffset
            );
            return Optional.of(SFMContextTextCoordinates.atLineColumn(
                    currentText,
                    projected.line(),
                    projected.column()
            ));
        } catch (IllegalArgumentException incompatibleProjection) {
            return Optional.empty();
        }
    }
{% endif %}

{% if features.dev_119 and features.dev_explorer_editor %}
    public void focusSymbolHit(SymbolHit hit) {
        Objects.requireNonNull(hit, "hit");
{% if features.dev_explorer_editor %}
        SFMDrawCanvasModel.CanvasGlyph glyph = model()
                .documentIndex(this.font.width(" "), this.font.lineHeight)
{% else %}
        SFMDrawCanvasModel.CanvasGlyph glyph = SFMDrawCanvasDocumentIndex.build(model().glyphs(), this.font.width(" "), this.font.lineHeight)
{% endif %}
                .orderedGlyphs()
                .get(hit.range().glyphStart());
{% if features.dev_explorer_editor and features.dev_119 %}
        collapsePointerSelectionAtCanvas(glyph.x(), glyph.y());
{% else %}
        model().setActiveCursors(glyph.x(), glyph.y());
        focusMainCanvas();
        rememberCursorPosition();
{% endif %}
    }
{% endif %}

{% if features.dev_explorer_editor %}
    public void focusContextAtScreen(double mouseX, double mouseY) {
{% if features.dev_119 and features.dev_explorer_editor %}
        if (splitCanvas != null) {
            splitCanvas.focus(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
            return;
        }
{% endif %}
{% if features.dev_explorer_editor and features.dev_119 %}
        collapsePointerSelectionAtCanvas(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
{% else %}
        model().setActiveCursors(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
        focusMainCanvas();
        rememberCursorPosition();
{% endif %}
    }
{% endif %}

    /** Whether a context click should retain the currently published exact range. */
{% if features.dev_explorer_editor %}
    public boolean hasNonEmptyExactSelectionAtScreen(double mouseX, double mouseY) {
{% if features.dev_119 and features.dev_explorer_editor %}
        if (splitCanvas != null) return splitCanvas.containsSelection(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
{% endif %}
{% if features.dev_explorer_editor and features.dev_119 %}
        Optional<SFMExactDocumentSelectionPublication> publication = currentExactDocumentSelectionPublication();
        if (publication.isEmpty()) return false;
        SFMExactDocumentSelectionPublication exact = publication.orElseThrow();
        SFMTextEditorPointerSelection.Layout layout = pointerSelectionLayout(exact.coordinateText());
        SFMTextDocumentPosition position = layout.positionAtCanvas(
                screenToCanvasX(mouseX),
                screenToCanvasY(mouseY)
        );
        return SFMTextEditorPointerSelection.containsNonEmptySelection(exact.selections(), position);
{% else %}
        throw new UnsupportedOperationException("Exact Canvas pointer selection queries require editor_pointer_actions and canvas_cursor_projection");
{% endif %}
    }
{% endif %}

{% if features.dev_explorer_editor and features.dev_119 %}
    private void beginPointerSelection(double mouseX, double mouseY) {
        SFMTextEditorPointerSelection.Layout layout = pointerSelectionLayout(pointerCoordinateText());
        SFMTextDocumentPosition anchor = layout.positionAtCanvas(
                screenToCanvasX(mouseX),
                screenToCanvasY(mouseY)
        );
        pointerSelectionGesture = new PointerSelectionGesture(
                layout,
                documentGeneration,
                model().contentRevision(),
                anchor
        );
        applyPointerSelection(layout, anchor, anchor);
    }
{% endif %}

{% if features.dev_explorer_editor and features.dev_119 %}
    private boolean updatePointerSelection(double mouseX, double mouseY) {
        PointerSelectionGesture gesture = pointerSelectionGesture;
        if (gesture == null) return false;
        if (gesture.documentGeneration() != documentGeneration
                || gesture.modelContentRevision() != model().contentRevision()) {
{% if features.dev_explorer_editor and features.dev_119 %}
            pointerSelectionGesture = null;
{% endif %}
            return false;
        }
        SFMTextDocumentPosition active = gesture.layout().positionAtCanvas(
                screenToCanvasX(mouseX),
                screenToCanvasY(mouseY)
        );
        applyPointerSelection(gesture.layout(), gesture.anchor(), active);
        return true;
    }
{% endif %}

{% if features.dev_explorer_editor and features.dev_119 %}
    private void collapsePointerSelectionAtCanvas(double canvasX, double canvasY) {
{% if features.dev_explorer_editor and features.dev_119 %}
        pointerSelectionGesture = null;
{% endif %}
        SFMTextEditorPointerSelection.Layout layout = pointerSelectionLayout(pointerCoordinateText());
        SFMTextDocumentPosition position = layout.positionAtCanvas(canvasX, canvasY);
        applyPointerSelection(layout, position, position);
    }
{% endif %}

{% if features.dev_explorer_editor and features.dev_119 %}
    private void applyPointerSelection(
            SFMTextEditorPointerSelection.Layout layout,
            SFMTextDocumentPosition anchor,
            SFMTextDocumentPosition active
    ) {
        var point = exactSelectionGeometry(layout.coordinateText()).point(active);
        model().replaceCursors(List.of(new SFMDrawCanvasModel.CursorPosition(point.x(), point.y())));
        publishExactDocumentSelections(layout.coordinateText(), List.of(new SFMTextDocumentSelection(
                "pointer-primary",
                anchor,
                active,
                true
        )));
        focusMainCanvas();
        rememberCursorPosition();
    }
{% endif %}

{% if features.dev_explorer_editor and features.dev_119 %}
    private void rememberNavigationPosition(Optional<SFMTextDocumentSelection> previous, boolean extend) {
        if (previous.isEmpty()) {
            rememberCursorPosition();
            return;
        }
        var layout = pointerSelectionLayout(pointerCoordinateText());
        var active = layout.positionAtCanvas(model().cursorCanvasX(), model().cursorCanvasY());
        var selection = selectionAfterNavigation(previous.orElseThrow(), active, extend);
{% if features.dev_explorer_editor and features.dev_119 %}
        pointerSelectionGesture = null;
{% endif %}
        applyPointerSelection(layout, selection.anchor(), selection.active());
    }
{% endif %}

{% if features.dev_explorer_editor %}
    static SFMTextDocumentSelection selectionAfterNavigation(
            SFMTextDocumentSelection previous, SFMTextDocumentPosition active, boolean extend
    ) {
        return new SFMTextDocumentSelection("pointer-primary", extend ? previous.anchor() : active, active, true);
    }
{% endif %}

{% if features.dev_explorer_editor and features.dev_119 %}
    private SFMTextEditorPointerSelection.Layout pointerSelectionLayout(String coordinateText) {
        loadInitialContent();
        return SFMTextEditorPointerSelection.capture(
                coordinateText,
{% if features.dev_explorer_editor %}
                model().documentIndex(this.font.width(" "), this.font.lineHeight),
{% else %}
                SFMDrawCanvasDocumentIndex.build(model().glyphs(), this.font.width(" "), this.font.lineHeight),
{% endif %}
                this.font.width(" "),
                this.font.lineHeight
        );
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private String pointerCoordinateText() {
        loadInitialContent();
{% if features.dev_explorer_editor %}
        if (exactEditedRevision == model().contentRevision() && exactEditedText != null) return exactEditedText;
{% endif %}
        String projected = getCurrentText();
        if (openContext != null && projected.equals(initialCanvasProjectionText)) {
            return baselineExactText;
        }
        return projected;
    }
{% endif %}

{% if features.dev_119 and features.dev_explorer_editor %}
    public Optional<SymbolHit> symbolHitAtScreen(double mouseX, double mouseY) {
        return symbolHitAtScreen(mouseX, mouseY, Optional.empty());
    }
{% endif %}

{% if features.dev_119 and features.dev_explorer_editor %}
    public Optional<SymbolHit> symbolHitAtScreen(
            double mouseX,
            double mouseY,
            Optional<SFMJavaInteractionMap.Result> interactionMap
    ) {
        // The inline backing model has different geometry from the split canvas.
        // Context selection is projected by the split canvas directly to its source.
{% if features.dev_119 and features.dev_explorer_editor %}
        if (splitCanvas != null || openContext == null) return Optional.empty();
{% else %}
        if (openContext == null) return Optional.empty();
{% endif %}
{% if features.dev_explorer_editor %}
        SFMDrawCanvasDocumentIndex index = model().documentIndex(this.font.width(" "), this.font.lineHeight);
{% else %}
        SFMDrawCanvasDocumentIndex index = SFMDrawCanvasDocumentIndex.build(model().glyphs(), this.font.width(" "), this.font.lineHeight);
{% endif %}
        SFMDrawCanvasModel.CanvasGlyph glyph = index.glyphAt(
                screenToCanvasX(mouseX),
                screenToCanvasY(mouseY)
        ).orElse(null);
        if (glyph == null) return Optional.empty();
        int offset = index.utf16OffsetOf(glyph).orElse(-1);
        int glyphOrdinal = index.glyphOrdinalOf(glyph).orElse(-1);
        if (offset < 0 || glyphOrdinal < 0) return Optional.empty();
        String text = index.projection().text();
        Optional<SymbolHit> semantic = interactionMap.flatMap(map ->
                interactionMapHit(index, glyphOrdinal, offset, text, map));
        if (semantic.isPresent()) return semantic;
        SFMJavaCanvasInteractionRegions.Region region = javaInteractionRegions(text)
                .atUtf16(offset)
                .orElse(null);
        if (region == null) return Optional.empty();
        int start = region.utf16Start();
        int end = region.utf16End();
        SFMDrawCanvasModel.CanvasGlyph first = firstGlyph(index, start, end);
        SFMDrawCanvasModel.CanvasGlyph last = lastGlyph(index, start, end);
        if (first == null || last == null) return Optional.empty();
        int firstOrdinal = index.glyphOrdinalOf(first).orElse(-1);
        int finalOrdinal = index.glyphOrdinalOf(last).orElse(-1);
        if (firstOrdinal < 0 || finalOrdinal < firstOrdinal) return Optional.empty();
        return Optional.of(new SymbolHit(
                SFMSymbolHoverIdentity.TextGlyphRange.fromUtf16(
                        text,
                        start,
                        end,
                        firstOrdinal,
                        finalOrdinal + 1
                ),
                glyphOrdinal,
                region.kind().name().toLowerCase(java.util.Locale.ROOT),
                region.navigationUtf16Offset(),
                Optional.empty(),
                Optional.empty(),
                0
        ));
    }
{% endif %}

{% if features.dev_119 and features.dev_explorer_editor %}
    private Optional<SymbolHit> interactionMapHit(
            SFMDrawCanvasDocumentIndex index,
            int glyphOrdinal,
            int utf16Offset,
            String text,
            SFMJavaInteractionMap.Result map
    ) {
        if (map.outcome() != SFMJavaInteractionMap.Outcome.SUCCESS
                || map.documentGeneration() != documentGeneration
{% if features.dev_119 %}
                || !map.document().contentHash().equals(ca.teamdman.sfm.client.symbol.SFMDefinitionRequest.sha256(text))) {
{% else %}
                || !map.document().contentHash().equals(SFMContextTextCoordinates.sha256(text))) {
{% endif %}
            return Optional.empty();
        }
        long byteOffset = SFMContextTextCoordinates.atUtf16Offset(text, utf16Offset).byteOffset();
        SFMJavaInteractionMap.Region region = map.mostSpecificRegionAtByte(byteOffset).orElse(null);
        if (region == null || map.classification(region.id()).isEmpty()) return Optional.empty();
        int start;
        int end;
        try {
            List<Integer> offsets = SFMContextTextCoordinates.utf16OffsetsAtUtf8Bytes(
                    text,
                    List.of(Math.toIntExact(region.startByte()), Math.toIntExact(region.endByte()))
            );
            start = offsets.get(0);
            end = offsets.get(1);
        } catch (ArithmeticException | IllegalArgumentException invalidProjection) {
            return Optional.empty();
        }
        SFMDrawCanvasModel.CanvasGlyph first = firstGlyph(index, start, end);
        SFMDrawCanvasModel.CanvasGlyph last = lastGlyph(index, start, end);
        if (first == null || last == null) return Optional.empty();
        int firstOrdinal = index.glyphOrdinalOf(first).orElse(-1);
        int finalOrdinal = index.glyphOrdinalOf(last).orElse(-1);
        if (firstOrdinal < 0 || finalOrdinal < firstOrdinal) return Optional.empty();
        return Optional.of(new SymbolHit(
                SFMSymbolHoverIdentity.TextGlyphRange.fromUtf16(
                        text, start, end, firstOrdinal, finalOrdinal + 1),
                glyphOrdinal,
                region.semanticKind(),
                start,
                Optional.of(region.id()),
                Optional.of(map.semanticFingerprint()),
                map.semanticGeneration()
        ));
    }
{% endif %}

{% if features.dev_119 and features.dev_explorer_editor %}
    private SFMJavaCanvasInteractionRegions.Index javaInteractionRegions(String text) {
        long revision = model().contentRevision();
        if (javaInteractionRegionIndex == null
                || javaInteractionRegionRevision != revision
                || !javaInteractionRegionIndex.text().equals(text)) {
            javaInteractionRegionIndex = SFMJavaCanvasInteractionRegions.index(text);
            javaInteractionRegionRevision = revision;
        }
        return javaInteractionRegionIndex;
    }
{% endif %}

{% if features.dev_119 and features.dev_explorer_editor %}
    private static SFMDrawCanvasModel.CanvasGlyph firstGlyph(
            SFMDrawCanvasDocumentIndex index,
            int start,
            int end
    ) {
        List<SFMDrawCanvasModel.CanvasGlyph> byChar = index.projection().glyphsByCharIndex();
        for (int offset = start; offset < end; offset++) {
            SFMDrawCanvasModel.CanvasGlyph glyph = byChar.get(offset);
            if (glyph != null) return glyph;
        }
        return null;
    }
{% endif %}

{% if features.dev_119 and features.dev_explorer_editor %}
    private static SFMDrawCanvasModel.CanvasGlyph lastGlyph(
            SFMDrawCanvasDocumentIndex index,
            int start,
            int end
    ) {
        List<SFMDrawCanvasModel.CanvasGlyph> byChar = index.projection().glyphsByCharIndex();
        for (int offset = end - 1; offset >= start; offset--) {
            SFMDrawCanvasModel.CanvasGlyph glyph = byChar.get(offset);
            if (glyph != null) return glyph;
        }
        return null;
    }
{% endif %}

{% if features.dev_119 and features.dev_explorer_editor %}
    public void setSymbolHoverUnderline(Optional<SFMSymbolHoverIdentity.TextGlyphRange> range) {
        symbolHoverUnderline = Objects.requireNonNull(range, "range");
    }
{% endif %}

{% if features.dev_119 and features.dev_explorer_editor %}
    private ca.teamdman.sfm.client.screen.text_editor.SFMReviewSplitCanvas splitCanvas;
{% endif %}

{% if features.dev_119 and features.dev_explorer_editor %}
    public void setSplitDocument(ca.teamdman.sfm.client.review.release_review.SFMReleaseReviewSurfaceRuntime.SplitDocument document) {
        if (splitCanvas == null) {
            splitCanvas = new ca.teamdman.sfm.client.screen.text_editor.SFMReviewSplitCanvas(document, font);
            splitCanvas.decorations(documentDecorations);
            // Reading starts at the first present source, at the normal font size.
            // Fit Width remains explicit: a single long literal must not shrink
            // the entire preview into illegible pixels on first open.
            zoom = 1.0;
            cameraX = splitCanvas.contentLeft() + width / 2.0 - 24;
            cameraY = height / 2.0 - 48;
        }
    }
{% endif %}

{% if features.dev_119 and features.dev_explorer_editor %}
    private void fitSplitCanvas() {
        double left = splitCanvas.contentLeft(), right = splitCanvas.contentRight();
        zoom = Mth.clamp(Math.min(1.0, Math.max(24, width - 48) / Math.max(1, right - left)), MIN_ZOOM, MAX_ZOOM);
        cameraX = (left + right) / 2;
        cameraY = (height / 2.0 - 48) / zoom;
    }
{% endif %}

{% if features.dev_explorer_editor %}
    public void setDocumentDecorations(List<SFMTextDocumentDecoration> decorations) {
        documentDecorations = List.copyOf(Objects.requireNonNull(decorations, "decorations"));
{% if features.dev_119 and features.dev_explorer_editor %}
        if (splitCanvas != null) splitCanvas.decorations(documentDecorations);
{% endif %}
    }
{% endif %}

    /** A generated diff uses exact original-source spans, never parses the diff as Java. */
{% if features.dev_explorer_editor %}
    public void setSourceMappedSyntaxStyles(String exactText, List<SFMDrawCanvasRemoteSyntaxStyles.FormattingSpan> spans) {
        if (!pointerCoordinateText().equals(exactText)) {
            SFM.LOGGER.info("SFM_REVIEW_SURFACE_SYNTAX_REJECTED reason=document_changed spans={}", spans.size());
            return;
        }
{% if features.dev_119 and features.dev_explorer_editor %}
        if (splitCanvas != null) splitCanvas.styles(spans);
{% endif %}
        try {
            setRemoteSyntaxStyles(SFMDrawCanvasRemoteSyntaxStyles.projectPinned(
                    model().glyphs(), this.font.lineHeight, exactText, spans));
            SFM.LOGGER.info("SFM_REVIEW_SURFACE_SYNTAX_APPLIED spans={} glyphs={}", spans.size(), remoteStyledGlyphs.size());
        } catch (IllegalArgumentException staleLayout) {
            // Decoration failure must never turn an asynchronous style reply
            // into a render-thread crash; keep the document readable.
            publishRemoteSyntaxFailure(staleLayout);
        }
    }
{% endif %}

{% if features.dev_explorer_editor %}
    public List<SFMTextDocumentDecoration> documentDecorations() {
        return documentDecorations;
    }
{% endif %}

    public int remoteStyledGlyphCount() {
        return remoteStyledGlyphs.size();
    }

    /** Exact pointer hit retained separately from the decoration's paint channels. */
{% if features.dev_explorer_editor %}
    public record DocumentDecorationHit(
            SFMTextDocumentDecoration decoration,
            boolean gutterMarker
    ) {
        public DocumentDecorationHit {
            Objects.requireNonNull(decoration, "decoration");
        }
    }
{% endif %}

    /**
     * Returns every decoration under the pointer in stable source order.  A
     * range and its gutter marker are one object hit, so overlapping comments
     * can be presented as a deliberate choice instead of whichever happened
     * to paint last.
     */
{% if features.dev_explorer_editor %}
    public List<DocumentDecorationHit> documentDecorationHitsAtScreen(double mouseX, double mouseY) {
{% if features.dev_119 and features.dev_explorer_editor %}
        if (splitCanvas != null) return splitCanvas.hits(screenToCanvasX(mouseX), screenToCanvasY(mouseY))
                .stream().map(hit -> new DocumentDecorationHit(hit.decoration(), hit.gutterMarker())).toList();
{% endif %}
        ArrayList<DocumentDecorationHit> hits = new ArrayList<>();
        for (SFMTextDocumentDecoration decoration : documentDecorations) {
            List<TextHighlightRow> rows;
            try {
                rows = documentDecorationRows(decoration);
            } catch (IllegalArgumentException ignoredStaleDecoration) {
                continue;
            }
            boolean rangeHit = false;
            for (TextHighlightRow row : rows) {
                if (contains(screenBounds(row), mouseX, mouseY)) {
                    rangeHit = true;
                    break;
                }
            }
            boolean gutterHit = false;
            if (!rows.isEmpty() && decoration.gutterMarker().isPresent()) {
                TextHighlightRow first = rows.get(0);
                CanvasRect rowBounds = screenBounds(first);
                String marker = decoration.gutterMarker().orElseThrow();
                double markerRight = Math.max(2, canvasToScreenX(0) - 3);
                double markerLeft = Math.max(0, markerRight - font.width(marker) - 2);
                CanvasRect markerBounds = new CanvasRect(
                        markerLeft,
                        rowBounds.top(),
                        Math.max(markerLeft + 1, markerRight),
                        rowBounds.bottom()
                );
                gutterHit = contains(markerBounds, mouseX, mouseY);
            }
            if (rangeHit || gutterHit) hits.add(new DocumentDecorationHit(decoration, gutterHit));
        }
        return List.copyOf(hits);
    }
{% endif %}

{% if features.dev_119 and features.dev_explorer_editor %}
    public Optional<ca.teamdman.sfm.client.screen.text_editor.SFMReviewSplitCanvas.MetadataObject>
    reviewSurfaceMetadataAtScreen(double mouseX, double mouseY) {
        if (splitCanvas == null) return Optional.empty();
        Optional<ca.teamdman.sfm.client.screen.text_editor.SFMReviewSplitCanvas.MetadataObject> fixed =
                splitCanvas.fixedMetadataAt(mouseX, mouseY);
        return fixed.isPresent() ? fixed
                : splitCanvas.canvasMetadataAt(screenToCanvasX(mouseX), screenToCanvasY(mouseY));
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private Optional<SFMTextDocumentPosition> contextTextPosition(
            SFMDrawCanvasModel.CanvasCursor cursor,
            SFMDrawCanvasDocumentIndex index,
            String currentText
    ) {
        SFMDrawCanvasSyntaxHighlightingHelper.CanvasDocumentProjection canvas = index.projection();
        if (canvas.text().isEmpty()) {
            return currentText.isEmpty()
                    ? Optional.of(SFMContextTextCoordinates.atUtf16Offset(currentText, 0))
                    : Optional.empty();
        }
        SFMDrawCanvasModel.CanvasGlyph hit = index.glyphAt(cursor.x(), cursor.y()).orElse(null);

        int projectedOffset = -1;
        if (hit != null) {
            projectedOffset = index.utf16OffsetOf(hit).orElse(-1);
        } else {
            SFMDrawCanvasModel.CanvasGlyph finalGlyph = index.finalGlyphOnVisualRow(cursor.y()).orElse(null);
            if (finalGlyph != null && cursor.x() >= finalGlyph.x() + finalGlyph.width()) {
                int start = index.utf16OffsetOf(finalGlyph).orElse(-1);
                if (start >= 0) projectedOffset = start + finalGlyph.text().length();
            }
        }
        if (projectedOffset < 0) return Optional.empty();
        SFMTextDocumentPosition projected = SFMContextTextCoordinates.atUtf16Offset(
                canvas.text(),
                projectedOffset
        );
        try {
            return Optional.of(SFMContextTextCoordinates.atLineColumn(
                    currentText,
                    projected.line(),
                    projected.column()
            ));
        } catch (IllegalArgumentException incompatibleBaseline) {
            return Optional.empty();
        }
    }
{% endif %}

{% if features.dev_explorer_editor %}
{% if targets.mc_1_21_1 %}
    private void renderExactDocumentSelections(GuiGraphics poseStack) {
{% else %}
    private void renderExactDocumentSelections(PoseStack poseStack) {
{% endif %}
        Optional<SFMExactDocumentSelectionPublication> published = currentExactDocumentSelectionPublication();
        if (published.isEmpty()) return;
        SFMExactDocumentSelectionPublication publication = published.orElseThrow();
        try {
            if (paintedSelectionPublication != publication) {
                var geometry = exactSelectionGeometry(publication.coordinateText());
                var rectangles = new ArrayList<ca.teamdman.sfm.client.screen.text_editor.SFMTextCanvasGeometry.Rect>();
                for (var selection : publication.selections()) rectangles.addAll(geometry.rectangles(selection.orderedRange()));
                paintedSelectionRectangles = List.copyOf(rectangles);
                paintedSelectionPublication = publication;
            }
        } catch (RuntimeException malformedRange) {
            suspendExactDocumentSelections(
                    SFMExactDocumentSelectionPublication.DiagnosticCode.MALFORMED_PUBLICATION,
                    "Exact document selection rendering was suspended: " + failureMessage(malformedRange)
            );
            return;
        }
        // The cached exact geometry is independent of the camera. Cull before drawing.
        for (var rect : paintedSelectionRectangles) {
            int left = (int) Math.floor(canvasToScreenX(rect.left()));
            int top = (int) Math.floor(canvasToScreenY(rect.top()));
            int right = (int) Math.ceil(canvasToScreenX(rect.right()));
            int bottom = (int) Math.ceil(canvasToScreenY(rect.bottom()));
            if (right > 0 && left < width && bottom > 0 && top < height)
                fill(poseStack, left, top, right, bottom, 0x8042647A);
        }
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private ca.teamdman.sfm.client.screen.text_editor.SFMTextCanvasGeometry exactSelectionGeometry(String text) {
{% if features.dev_explorer_editor %}
        var index = model().documentIndex(font.width(" "), font.lineHeight);
{% else %}
        var index = SFMDrawCanvasDocumentIndex.build(model().glyphs(), font.width(" "), font.lineHeight);
{% endif %}
        if (selectionGeometryIndex != index || !Objects.equals(selectionGeometryText, text)) {
            var next = ca.teamdman.sfm.client.screen.text_editor.SFMTextCanvasGeometry.capture(
                    text, index, font.width(" "), font.lineHeight);
            selectionGeometry = next;
            selectionGeometryIndex = index;
            selectionGeometryText = text;
        }
        return selectionGeometry;
    }
{% endif %}

{% if features.dev_explorer_editor %}
{% if targets.mc_1_21_1 %}
    private void renderDocumentDecorationBackgrounds(GuiGraphics poseStack) {
{% else %}
    private void renderDocumentDecorationBackgrounds(PoseStack poseStack) {
{% endif %}
        for (SFMTextDocumentDecoration decoration : documentDecorations) {
            if (decoration.backgroundArgb().isEmpty()) continue;
            try {
                for (TextHighlightRow row : documentDecorationRows(decoration)) {
                    renderTextHighlightRow(poseStack, row, decoration.backgroundArgb().getAsInt());
                }
            } catch (IllegalArgumentException ignoredStaleDecoration) {
                // A generation-bound panel refresh will replace stale geometry.
            }
        }
    }
{% endif %}

{% if features.dev_explorer_editor %}
{% if targets.mc_1_21_1 %}
    private void renderDocumentDecorationUnderlines(GuiGraphics poseStack) {
{% else %}
    private void renderDocumentDecorationUnderlines(PoseStack poseStack) {
{% endif %}
        for (SFMTextDocumentDecoration decoration : documentDecorations) {
            List<TextHighlightRow> rows;
            try {
                rows = documentDecorationRows(decoration);
            } catch (IllegalArgumentException ignoredStaleDecoration) {
                continue;
            }
            if (decoration.underlineArgb().isPresent()) {
                for (TextHighlightRow row : rows) {
                    renderTextUnderlineRow(poseStack, row, decoration.underlineArgb().getAsInt());
                }
            }
            if (!rows.isEmpty() && decoration.gutterMarker().isPresent()) {
                TextHighlightRow first = rows.get(0);
                int top = (int) Math.floor(canvasToScreenY((double) first.line() * font.lineHeight));
                int left = (int) Math.floor(canvasToScreenX(0));
                String marker = decoration.gutterMarker().orElseThrow();
                SFMFontUtils.draw(poseStack, font, marker, Math.max(2, left - font.width(marker) - 3), top, decoration.underlineArgb().orElse(0xFF60A5FA), false);
            }
        }
    }
{% endif %}

    /** Rendering and hit testing must address the same exact source, not reconstructed glyph text. */
{% if features.dev_explorer_editor %}
    private List<TextHighlightRow> documentDecorationRows(SFMTextDocumentDecoration decoration) {
        return textHighlightCache.rows(pointerCoordinateText(), decoration.range());
    }
{% endif %}

{% if features.dev_explorer_editor %}
{% if targets.mc_1_21_1 %}
    private void renderTextUnderlineRow(GuiGraphics poseStack, TextHighlightRow row, int colour) {
{% else %}
    private void renderTextUnderlineRow(PoseStack poseStack, TextHighlightRow row, int colour) {
{% endif %}
        CanvasRect bounds = screenBounds(row);
        int left = (int) Math.floor(bounds.left());
        int right = (int) Math.ceil(bounds.right());
        int bottom = (int) Math.ceil(bounds.bottom());
        fill(poseStack, left, bottom - 1, Math.max(left + 1, right), bottom, colour);
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private void renderTextHighlightRow(
{% if targets.mc_1_21_1 %}
            GuiGraphics poseStack,
{% else %}
            PoseStack poseStack,
{% endif %}
            TextHighlightRow row,
            int colour
    ) {
        CanvasRect bounds = screenBounds(row);
        int left = (int) Math.floor(bounds.left());
        int top = (int) Math.floor(bounds.top());
        int right = (int) Math.ceil(bounds.right());
        int bottom = ca.teamdman.sfm.client.text_editor.SFMTextHighlightRaster.boundary(bounds.bottom());
        fill(poseStack, left, top, right, bottom, colour);
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private CanvasRect screenBounds(TextHighlightRow row) {
        double canvasX = font.width(row.lineText().substring(0, row.startUtf16()));
        double canvasY = (double) row.line() * font.lineHeight;
        double canvasWidth = Math.max(
                1,
                font.width(row.lineText().substring(row.startUtf16(), row.endUtf16()))
        );
        return new CanvasRect(
                canvasToScreenX(canvasX),
                canvasToScreenY(canvasY),
                canvasToScreenX(canvasX + canvasWidth),
                canvasToScreenY(canvasY + font.lineHeight)
        );
    }
{% endif %}

    private static boolean contains(CanvasRect bounds, double x, double y) {
        return x >= bounds.left() && x < bounds.right()
                && y >= bounds.top() && y < bounds.bottom();
    }

    /**
     * Pure range-to-row projection shared by rendering and focused regression
     * tests.  A half-open range ending at column zero on the empty line after
     * a trailing newline is valid and contributes no rectangle for that final
     * line.
     */
{% if features.dev_explorer_editor %}
    static final class TextHighlightCache {
        private String text;
        private final java.util.Map<SFMTextDocumentRange, List<TextHighlightRow>> rows =
                new java.util.HashMap<>();
        private int retainedRows;
        private long retainedCharacters;
        private long projectionCount;

        List<TextHighlightRow> rows(String nextText, SFMTextDocumentRange range) {
            if (!Objects.equals(text, nextText)) {
                text = Objects.requireNonNull(nextText, "text");
                rows.clear();
                retainedRows = 0;
                retainedCharacters = 0;
            }
            List<TextHighlightRow> cached = rows.get(range);
            if (cached != null) return cached;
            projectionCount++;
            List<TextHighlightRow> projected = textHighlightRows(text, range);
            // Per-document ownership and a bounded row budget avoid retaining
            // old revisions or an unbounded collection of pointer selections.
            long characters = projected.stream().mapToLong(row -> row.lineText().length()).sum();
            if (rows.size() < 8192 && retainedRows + projected.size() <= 32768
                    && retainedCharacters + characters <= 1_048_576) {
                rows.put(range, projected);
                retainedRows += projected.size();
                retainedCharacters += characters;
            }
            return projected;
        }

        long projectionCount() { return projectionCount; }
        int cachedRangeCount() { return rows.size(); }
    }
{% endif %}

{% if features.dev_explorer_editor %}
    static List<TextHighlightRow> textHighlightRows(String text, SFMTextDocumentRange range) {
        Objects.requireNonNull(text, "text");
        Objects.requireNonNull(range, "range").validateAgainst(text);
        ArrayList<TextHighlightRow> rows = new ArrayList<>();
        for (int line = range.start().line(); line <= range.end().line(); line++) {
            // The end of a multi-line half-open range at column zero is an
            // insertion point, not a painted row. This includes EOF after LF
            // or CRLF and avoids probing a projection that has no glyph row.
            if (line == range.end().line()
                    && range.end().column() == 0
                    && line > range.start().line()) break;
            String value = lineText(text, line);
            int lineCodePoints = value.codePointCount(0, value.length());
            int startColumn = line == range.start().line() ? range.start().column() : 0;
            int endColumn = line == range.end().line() ? range.end().column() : lineCodePoints;
            if (startColumn >= endColumn) continue;
            int startIndex = value.offsetByCodePoints(0, startColumn);
            int endIndex = value.offsetByCodePoints(0, endColumn);
            rows.add(new TextHighlightRow(line, value, startIndex, endIndex));
        }
        return List.copyOf(rows);
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private CanvasTextPoint canvasPoint(String text, SFMTextDocumentPosition position) {
        String line = lineText(text, position.line());
        int codePoints = line.codePointCount(0, line.length());
        if (position.column() > codePoints) {
            throw new IllegalArgumentException("Text column lies beyond line " + position.line());
        }
        int end = line.offsetByCodePoints(0, position.column());
        return new CanvasTextPoint(font.width(line.substring(0, end)), (double) position.line() * font.lineHeight);
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private static String lineText(String text, int requestedLine) {
        int line = 0;
        int start = 0;
        for (int index = 0; index < text.length(); index++) {
            char value = text.charAt(index);
            if (value != '\r' && value != '\n') continue;
            if (line == requestedLine) return text.substring(start, index);
            if (value == '\r' && index + 1 < text.length() && text.charAt(index + 1) == '\n') index++;
            line++;
            start = index + 1;
        }
        if (line == requestedLine) return text.substring(start);
        throw new IllegalArgumentException("Text line lies beyond the document: " + requestedLine);
    }
{% endif %}

    private record CanvasTextPoint(double x, double y) {
    }

{% if features.dev_explorer_editor and features.dev_119 %}
    private record PointerSelectionGesture(
            SFMTextEditorPointerSelection.Layout layout,
            long documentGeneration,
            long modelContentRevision,
            SFMTextDocumentPosition anchor
    ) {
        private PointerSelectionGesture {
            Objects.requireNonNull(layout, "layout");
            Objects.requireNonNull(anchor, "anchor");
        }
    }
{% endif %}
{% else %}
    }
{% endif %}
{% endcase %}

{% if features.dev_core %}
    @Override
{% endif %}
    public boolean canSaveDocument() {
        return openContext != null;
    }

{% if features.dev_core %}
    @Override
{% endif %}
    public void saveDocumentAndClose() {
        if (openContext == null) {
            finishClose();
            return;
        }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_119 %}
        if (openContext.asynchronousSave() && !openContext.readOnly()) {
            saveDocumentAsync(true);
        } else if (saveDocumentInternal().saved()) finishClose();
{% else %}
{% if features.dev_explorer_editor %}
        if (saveDocumentInternal().saved()) finishClose();
{% else %}
        openContext.saveWriter().accept(getCurrentText());
        finishClose();
{% endif %}
{% endif %}
{% else %}
        saveDocument();
        finishClose();
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        saveDocument();
        finishClose();
{% endcase %}
    }

{% if features.dev_core %}
    @Override
{% endif %}
    public void saveDocument() {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_119 %}
        if (openContext != null && openContext.asynchronousSave() && !openContext.readOnly()) {
            saveDocumentAsync(false);
        } else saveDocumentInternal();
{% else %}
{% if features.dev_explorer_editor %}
        saveDocumentInternal();
{% else %}
        if (openContext != null) openContext.saveWriter().accept(getCurrentText());
{% endif %}
{% endif %}
    }

{% if features.dev_119 %}
    private void saveDocumentAsync(boolean closeAfter) {
        saveDiagnostic = Optional.of(ca.teamdman.sfm.client.text_editor.SFMTextDocumentSaveSession.SAVING.getComponent());
        boolean submitted = asyncSave.submit(getCurrentText(), closeAfter, openContext::saveDocumentAsync,
                work -> Minecraft.getInstance().execute(work), completion -> {
                    if (!openContext.saveHostIsCurrent()) return;
                    saveDiagnostic = completion.result().diagnostic();
                    if (completion.result().saved()) {
                        openContext.documentSaved(completion.submittedText());
                        baselineExactText = completion.submittedText();
                        initialCanvasProjectionText = completion.submittedText();
                        if (completion.mayClose(getCurrentText())
                                && !openContext.detachSaveAndCloseAfterSubmission()) finishClose();
                        else if (!completion.submittedText().equals(getCurrentText())) {
                            saveDiagnostic = Optional.of(ca.teamdman.sfm.client.text_editor.SFMTextDocumentSaveSession
                                    .SAVED_NEWER_EDITS.getComponent());
                        }
                    }
                });
        if (submitted && closeAfter && openContext.detachSaveAndCloseAfterSubmission()) {
            openContext.finishAsyncSaveClose();
        }
    }
{% endif %}
{% else %}
        if (openContext != null) {
            openContext.saveWriter().accept(getCurrentText());
        }
    }
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        if (openContext != null) {
            openContext.saveWriter().accept(getCurrentText());
        }
    }
{% endcase %}

{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor or features.dev_119 %}
    @Override
{% endif %}
    public void onDocumentHostClosed() {
{% if features.dev_119 %}
        asyncSave.detach();
{% endif %}
    }

{% if features.dev_explorer_editor %}
    private SFMTextDocumentSaveResult saveDocumentInternal() {
        if (openContext == null || openContext.readOnly()) {
            saveDiagnostic = Optional.empty();
            return SFMTextDocumentSaveResult.success();
        }
        SFMTextDocumentSaveResult result = openContext.saveDocument(getCurrentText());
        saveDiagnostic = result.diagnostic();
        if (result.saved()) {
            baselineExactText = getCurrentText();
            // Saving advances dirtiness only. The temporal revision graph is
            // owned by the host and deliberately remains intact.
            initialCanvasProjectionText = model.projectedText(this.font.width(" "), this.font.lineHeight);
        }
        return result;
    }
{% endif %}

{% if targets.mc_1_21_1 %}
    private void renderSaveDiagnostic(GuiGraphics poseStack) {
{% else %}
    private void renderSaveDiagnostic(PoseStack poseStack) {
{% endif %}
        if (saveDiagnostic.isEmpty()) return;
        String text = saveDiagnostic.orElseThrow().getString();
        int maximumWidth = Math.max(0, width - 124);
        if (maximumWidth <= 0) return;
        String rendered = font.plainSubstrByWidth(text, maximumWidth);
        SFMFontUtils.draw(
                poseStack,
                font,
                rendered,
                24,
                Math.max(2, height - 18),
{% if features.dev_119 %}
                asyncSave.pending() ? 0xFFFFFF77 : 0xFFFF7777,
{% else %}
                0xFFFF7777,
{% endif %}
                true
        );
    }

{% else %}
{% endif %}
{% endcase %}
{% if features.dev_core %}
    @Override
{% endif %}
    public void closeDocumentWithoutSaving() {
        onClose();
    }

{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
    private void finishClose() {
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    protected void finishClose() {
{% else %}
    private void finishClose() {
{% endif %}
{% endcase %}
        if (pushed) {
            SFMScreenChangeHelpers.popScreen();
        } else {
            Minecraft.getInstance().setScreen(previousScreen);
        }
    }

    private void onTryCloseStandalone() {
        if (model().glyphs().isEmpty()) {
            Minecraft.getInstance().setScreen(previousScreen);
            return;
        }
        ConfirmScreen exitWithoutSavingConfirmScreen = new ConfirmScreen(
                doClose -> {
                    SFMScreenChangeHelpers.popScreen();
                    if (doClose) {
                        Minecraft.getInstance().setScreen(previousScreen);
                    }
                },
                ISFMTextEditScreenOpenContext.EXIT_WITHOUT_SAVING_CONFIRM_SCREEN_TITLE.getComponent(),
                ISFMTextEditScreenOpenContext.EXIT_WITHOUT_SAVING_CONFIRM_SCREEN_MESSAGE.getComponent(),
                ISFMTextEditScreenOpenContext.EXIT_WITHOUT_SAVING_CONFIRM_SCREEN_YES_BUTTON.getComponent(),
                ISFMTextEditScreenOpenContext.EXIT_WITHOUT_SAVING_CONFIRM_SCREEN_NO_BUTTON.getComponent()
        );
        SFMScreenChangeHelpers.setOrPushScreen(exitWithoutSavingConfirmScreen);
        exitWithoutSavingConfirmScreen.setDelay(20);
    }

    private String getCurrentText() {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor %}
        if (exactEditedRevision == model().contentRevision() && exactEditedText != null) return exactEditedText;
{% endif %}
{% if features.dev_explorer_editor %}
        return model().documentIndex(this.font.width(" "), this.font.lineHeight).projection().text();
{% else %}
        return SFMDrawCanvasDocumentIndex.build(model().glyphs(), this.font.width(" "), this.font.lineHeight).projection().text();
{% endif %}
    }

    /** Exact current Text Editor V3 projection for controller-backed panel hosts. */
{% if features.dev_explorer_editor %}
    public String currentDocumentText() {
        loadInitialContent();
        return getCurrentText();
    }
{% endif %}

    /**
     * Checks out one authoritative immutable revision without replaying it as
     * synthetic keystrokes. Selection ranges become the editor's ordinary
     * multi-cursor glyph selection, so controller and user presentations share
     * the same rendering/input surface.
     */
{% if features.dev_explorer_editor %}
    public void checkoutDocument(
            String text,
            List<SFMTextDocumentRange> selectionRanges
    ) {
        Objects.requireNonNull(text, "text");
        Objects.requireNonNull(selectionRanges, "selectionRanges");
        ArrayList<SFMTextDocumentSelection> selections = new ArrayList<>();
        for (int index = 0; index < selectionRanges.size(); index++) {
            SFMTextDocumentRange range = Objects.requireNonNull(
                    selectionRanges.get(index), "selection range");
            range.validateAgainst(text);
            selections.add(new SFMTextDocumentSelection(
                    "selection-" + index, range.start(), range.end(), index == 0));
        }
        checkoutDocumentSelections(text, selections);
    }
{% endif %}

    /** Exact directional revision checkout used by the generic history host. */
{% if features.dev_explorer_editor %}
    public void checkoutDocumentSelections(
            String text,
            List<SFMTextDocumentSelection> selections
    ) {
{% if features.dev_119 %}
        Objects.requireNonNull(text, "text");
        Objects.requireNonNull(selections, "selections");
        loadInitialContent();
        boolean changed = !getCurrentText().equals(text);
        if (changed) {
            rememberHistoryLayout(pointerCoordinateText());
            var layout = historyLayouts.get(text);
            if (layout == null) model().replaceText(text, this.font::width, this.font.lineHeight);
            else model().replaceGlyphs(layout);
            exactEditedText = text;
            exactEditedRevision = model().contentRevision();
            documentChanged();
        }
        applyExactSelections(text, selections);
{% else %}
        throw new UnsupportedOperationException("Exact Canvas selection projection requires canvas_cursor_projection");
{% endif %}
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private void applyExactSelections(String text, List<SFMTextDocumentSelection> selections) {
{% if features.dev_119 %}
        var geometry = exactSelectionGeometry(text);
        SFMTextDocumentSelection.validateAllAgainst(text, selections);
        if (selections.stream().filter(SFMTextDocumentSelection::primary).count() > 1
                || selections.stream().map(SFMTextDocumentSelection::id).distinct().count() != selections.size())
            throw new IllegalArgumentException("Exact selections need unique IDs and at most one primary range");
        ArrayList<SFMTextDocumentSelection> validated = new ArrayList<>();
        ArrayList<SFMDrawCanvasModel.CursorPosition> cursors = new ArrayList<>();
        for (SFMTextDocumentSelection selection : selections.stream()
                .sorted(java.util.Comparator.comparing(SFMTextDocumentSelection::primary).reversed()).toList()) {
            validated.add(selection);
            var point = geometry.point(selection.active());
            cursors.add(new SFMDrawCanvasModel.CursorPosition(point.x(), point.y()));
        }
        if (cursors.isEmpty()) {
            SFMTextDocumentPosition end = SFMContextTextCoordinates.atUtf16Offset(text, text.length());
            var point = geometry.point(end);
            cursors.add(new SFMDrawCanvasModel.CursorPosition(point.x(), point.y()));
        }
        model().replaceCursors(cursors);
        publishExactDocumentSelections(text, validated);
        rememberCursorPosition();
{% else %}
        throw new UnsupportedOperationException("Exact Canvas selection projection requires canvas_cursor_projection");
{% endif %}
    }
{% endif %}

    /** Immutable worker input; generation/cursor checks reject results after a user edit or move. */
{% if features.dev_119 and features.dev_explorer_editor %}
    public record MatchSelectionCapture(String text, long documentGeneration, long modelRevision,
                                        long cursorFingerprint, List<SFMTextDocumentSelection> selections) {
        public MatchSelectionCapture { selections = List.copyOf(selections); }
    }
{% endif %}
{% if features.dev_119 and features.dev_explorer_editor %}
    public MatchSelectionCapture captureMatchSelection() {
        return new MatchSelectionCapture(pointerCoordinateText(), documentGeneration, model().contentRevision(),
                cursorFingerprint(), exactDocumentSelections().orElse(List.of()));
    }
{% endif %}
{% if features.dev_119 and features.dev_explorer_editor %}
    public boolean applyMatchSelection(MatchSelectionCapture capture, List<SFMTextDocumentSelection> selections) {
{% if features.dev_119 %}
        if (capture.documentGeneration() != documentGeneration || capture.modelRevision() != model().contentRevision()
                || capture.cursorFingerprint() != cursorFingerprint() || !capture.text().equals(pointerCoordinateText())) return false;
        applyExactSelections(capture.text(), selections);
        return true;
{% else %}
        throw new UnsupportedOperationException("Exact Canvas selection projection requires canvas_cursor_projection");
{% endif %}
    }
{% endif %}

    /** Exact selection witness remains valid until content or cursors change. */
{% if features.dev_explorer_editor %}
    public Optional<List<SFMTextDocumentSelection>> exactDocumentSelections() {
        return currentExactDocumentSelectionPublication()
                .map(SFMExactDocumentSelectionPublication::selections);
    }
{% endif %}

{% if features.dev_explorer_editor %}
    static SFMTextDocumentSelection entireDocumentSelection(String text) {
        return new SFMTextDocumentSelection("document-all",
                SFMContextTextCoordinates.atUtf16Offset(text, 0),
                SFMContextTextCoordinates.atUtf16Offset(text, text.length()), true);
    }
{% endif %}

{% if features.dev_explorer_editor %}
    public Optional<Component> exactDocumentSelectionsDiagnostic() {
        return exactDocumentSelectionState.diagnostic()
                .map(diagnostic -> Component.literal(
                        diagnostic.code().name().toLowerCase(java.util.Locale.ROOT)
                                + ": " + diagnostic.message()
                ));
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private void publishExactDocumentSelections(
            String coordinateText,
            List<SFMTextDocumentSelection> selections
    ) {
        SFMExactDocumentSelectionPublication.Identity identity =
                SFMExactDocumentSelectionPublication.Identity.forText(
                        exactDocumentAddress(),
                        coordinateText,
                        documentGeneration,
                        model().contentRevision(),
                        cursorFingerprint()
                );
        exactDocumentSelectionState = SFMExactDocumentSelectionPublication.State.publish(
                identity,
                coordinateText,
                selections
        );
        exactDocumentSelectionState.diagnostic().ifPresent(this::logExactDocumentSelectionDiagnostic);
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private Optional<SFMExactDocumentSelectionPublication> currentExactDocumentSelectionPublication() {
        Optional<SFMExactDocumentSelectionPublication> publication = exactDocumentSelectionState.publication();
        if (publication.isEmpty()) return Optional.empty();
        SFMExactDocumentSelectionPublication current = publication.orElseThrow();
        SFMExactDocumentSelectionPublication.Identity publishedIdentity = current.identity();
        String currentHash = publishedIdentity.documentGeneration() == documentGeneration
                && publishedIdentity.modelContentRevision() == model().contentRevision()
                ? publishedIdentity.contentSha256()
                : SFMContextTextCoordinates.sha256(getCurrentText());
        SFMExactDocumentSelectionPublication.Identity currentIdentity =
                new SFMExactDocumentSelectionPublication.Identity(
                        exactDocumentAddress(),
                        currentHash,
                        documentGeneration,
                        model().contentRevision(),
                        cursorFingerprint()
                );
        SFMExactDocumentSelectionPublication.State resolved = exactDocumentSelectionState.resolve(currentIdentity);
        if (resolved != exactDocumentSelectionState) {
            exactDocumentSelectionState = resolved;
            resolved.diagnostic().ifPresent(this::logExactDocumentSelectionDiagnostic);
        }
        return exactDocumentSelectionState.publication();
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private String exactDocumentAddress() {
        if (openContext != null) {
            Optional<String> addressed = openContext.documentSnapshot()
                    .flatMap(SFMTextDocumentSnapshot::path)
                    .map(path -> path.canonical());
            if (addressed.isPresent()) return addressed.orElseThrow();
        }
        return "editor://" + syntaxOriginId;
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private void suspendExactDocumentSelections(
            SFMExactDocumentSelectionPublication.DiagnosticCode code,
            String message
    ) {
        exactDocumentSelectionState = exactDocumentSelectionState.suspend(code, message);
        exactDocumentSelectionState.diagnostic().ifPresent(this::logExactDocumentSelectionDiagnostic);
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private void logExactDocumentSelectionDiagnostic(
            SFMExactDocumentSelectionPublication.Diagnostic diagnostic
    ) {
        SFM.LOGGER.warn(
                "SFM_EXACT_DOCUMENT_SELECTION_INVALIDATED code={} address={} document_generation={} content_revision={} reason={}",
                diagnostic.code().name().toLowerCase(java.util.Locale.ROOT),
                exactDocumentAddress(),
                documentGeneration,
                model().contentRevision(),
                diagnostic.message()
        );
    }
{% endif %}

    private static String failureMessage(RuntimeException failure) {
        String message = failure.getMessage();
        return message == null || message.isBlank() ? failure.getClass().getSimpleName() : message;
    }

    public SFMDrawCanvasPerformanceTracker.Snapshot performanceEvidence() {
        return performanceTracker.snapshot();
    }

    public void beginWarmPerformanceMeasurement() {
        performanceTracker.beginWarmMeasurement();
    }

    private ResolvedViewportGlyphs resolveViewportGlyphs() {
        long startedNanos = System.nanoTime();
        int spaceWidth = this.font.width(" ");
        int lineHeight = this.font.lineHeight;
        double firstCanvasX = screenToCanvasX(0);
        double secondCanvasX = screenToCanvasX(this.width);
        double firstCanvasY = screenToCanvasY(0);
        double secondCanvasY = screenToCanvasY(this.height);
        double minimumX = Math.min(firstCanvasX, secondCanvasX);
        double minimumY = Math.min(firstCanvasY, secondCanvasY);
        double maximumX = Math.max(firstCanvasX, secondCanvasX);
        double maximumY = Math.max(firstCanvasY, secondCanvasY);
        long contentRevision = model().contentRevision();
        if (viewportGlyphCache != null && viewportGlyphCache.matches(
                contentRevision,
                spaceWidth,
                lineHeight,
                minimumX,
                minimumY,
                maximumX,
                maximumY,
                this.width,
                this.height
        )) {
            performanceTracker.viewportResolved(System.nanoTime() - startedNanos);
            return viewportGlyphCache.cacheHit();
        }
        SFMDrawCanvasDocumentIndex.Viewport viewport = new SFMDrawCanvasDocumentIndex.Viewport(
                minimumX, minimumY, maximumX, maximumY
        );
{% if features.dev_explorer_editor %}
        SFMDrawCanvasDocumentIndex.VisibleSlice slice = model()
                .documentIndex(spaceWidth, lineHeight)
{% else %}
        SFMDrawCanvasDocumentIndex.VisibleSlice slice = SFMDrawCanvasDocumentIndex.build(model().glyphs(), spaceWidth, lineHeight)
{% endif %}
                .visible(viewport);
        viewportGlyphCache = new ViewportGlyphCache(
                contentRevision,
                spaceWidth,
                lineHeight,
                minimumX,
                minimumY,
                maximumX,
                maximumY,
                this.width,
                this.height,
                slice,
                new ResolvedViewportGlyphs(slice, false)
        );
        performanceTracker.viewportResolved(System.nanoTime() - startedNanos);
        return new ResolvedViewportGlyphs(slice, true);
    }
{% else %}
        return SFMDrawCanvasSyntaxHighlightingHelper
                .projectCanvasDocument(model().glyphs(), this.font.width(" "), this.font.lineHeight)
                .text();
    }
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        return SFMDrawCanvasSyntaxHighlightingHelper
                .projectCanvasDocument(model().glyphs(), this.font.width(" "), this.font.lineHeight)
                .text();
    }
{% endcase %}

    private void initializeCamera() {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        if (!cameraInitialized) {
            cameraX = (this.width / 2.0D - DEFAULT_ORIGIN_MARGIN) / zoom;
            cameraY = (this.height / 2.0D - DEFAULT_ORIGIN_MARGIN) / zoom;
            cameraInitialized = true;
        } else {
            cameraX = resizeCameraAxis(cameraX, zoom, cameraViewportWidth, this.width);
            cameraY = resizeCameraAxis(cameraY, zoom, cameraViewportHeight, this.height);
{% else %}
        if (cameraInitialized) {
            return;
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        if (cameraInitialized) {
            return;
{% endcase %}
        }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        cameraViewportWidth = this.width;
        cameraViewportHeight = this.height;
    }

    static double resizeCameraAxis(
            double camera,
            double zoom,
            int previousViewportExtent,
            int nextViewportExtent
    ) {
        if (previousViewportExtent <= 0 || previousViewportExtent == nextViewportExtent) return camera;
        return camera + (nextViewportExtent - previousViewportExtent) / (2.0D * zoom);
{% else %}
        cameraX = (this.width / 2.0D - DEFAULT_ORIGIN_MARGIN) / zoom;
        cameraY = (this.height / 2.0D - DEFAULT_ORIGIN_MARGIN) / zoom;
        cameraInitialized = true;
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        cameraX = (this.width / 2.0D - DEFAULT_ORIGIN_MARGIN) / zoom;
        cameraY = (this.height / 2.0D - DEFAULT_ORIGIN_MARGIN) / zoom;
        cameraInitialized = true;
{% endcase %}
    }

    private void beginPan(
            double mouseX,
            double mouseY
    ) {
        panning = true;
        panAnchorMouseX = mouseX;
        panAnchorMouseY = mouseY;
        panAnchorCameraX = cameraX;
        panAnchorCameraY = cameraY;
    }

{% case minecraft_version %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
    private void renderGrid(GuiGraphicsExtractor guiGraphics) {
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
    private void renderGrid(GuiGraphics guiGraphics) {
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if targets.mc_1_21_1 %}
    private void renderGrid(GuiGraphics poseStack) {
{% else %}
    private void renderGrid(PoseStack poseStack) {
{% endif %}
{% else %}
    private void renderGrid(GuiGraphics guiGraphics) {
{% endif %}
{% endcase %}
        double step = visibleGridStep();
        double leftCanvas = screenToCanvasX(0);
        double rightCanvas = screenToCanvasX(this.width);
        double topCanvas = screenToCanvasY(0);
        double bottomCanvas = screenToCanvasY(this.height);

        int firstVertical = Mth.floor(leftCanvas / step);
        int lastVertical = Mth.ceil(rightCanvas / step);
        for (int gridX = firstVertical; gridX <= lastVertical; gridX++) {
            double canvasX = gridX * step;
            int screenX = (int) Math.round(canvasToScreenX(canvasX));
            int color = gridLineColor(gridX);
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            fill(poseStack, screenX, 0, screenX + 1, this.height, color);
{% else %}
            guiGraphics.fill( screenX, 0, screenX + 1, this.height, color);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            guiGraphics.fill( screenX, 0, screenX + 1, this.height, color);
{% endcase %}
        }

        int firstHorizontal = Mth.floor(topCanvas / step);
        int lastHorizontal = Mth.ceil(bottomCanvas / step);
        for (int gridY = firstHorizontal; gridY <= lastHorizontal; gridY++) {
            double canvasY = gridY * step;
            int screenY = (int) Math.round(canvasToScreenY(canvasY));
            int color = gridLineColor(gridY);
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            fill(poseStack, 0, screenY, this.width, screenY + 1, color);
{% else %}
            guiGraphics.fill( 0, screenY, this.width, screenY + 1, color);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            guiGraphics.fill( 0, screenY, this.width, screenY + 1, color);
{% endcase %}
        }

        int axisX = (int) Math.round(canvasToScreenX(0.0D));
        if (axisX >= 0 && axisX < this.width) {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            fill(poseStack, axisX, 0, axisX + 2, this.height, AXIS_Y);
{% else %}
            guiGraphics.fill( axisX, 0, axisX + 2, this.height, AXIS_Y);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            guiGraphics.fill( axisX, 0, axisX + 2, this.height, AXIS_Y);
{% endcase %}
        }
        int axisY = (int) Math.round(canvasToScreenY(0.0D));
        if (axisY >= 0 && axisY < this.height) {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            fill(poseStack, 0, axisY, this.width, axisY + 2, AXIS_X);
{% else %}
            guiGraphics.fill( 0, axisY, this.width, axisY + 2, AXIS_X);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            guiGraphics.fill( 0, axisY, this.width, axisY + 2, AXIS_X);
{% endcase %}
        }
    }

    private int gridLineColor(int gridIndex) {
        return Math.floorMod(gridIndex, (int) MAJOR_GRID_INTERVAL) == 0 ? MAJOR_GRID : MINOR_GRID;
    }

    private double visibleGridStep() {
        double step = BASE_GRID_STEP;
        while (step * zoom < MIN_GRID_PIXEL_STEP) {
            step *= 2.0D;
        }
        while (step * zoom >= MIN_GRID_PIXEL_STEP * 4.0D) {
            step /= 2.0D;
        }
        return step;
    }

{% if targets.mc_1_21_1 and features.inspection_workspace %}
    @ca.teamdman.sfm.common.util.MCVersionDependentBehaviour
    private void renderGlyphs(GuiGraphics graphics, List<SFMDrawCanvasModel.CanvasGlyph> visibleGlyphs) {
        graphics.pose().pushPose();
        try {
            graphics.pose().translate(canvasToScreenX(0), canvasToScreenY(0), 0.0D);
            graphics.pose().scale((float) zoom, (float) zoom, 1.0F);
            for (SFMDrawCanvasModel.CanvasGlyph glyph : visibleGlyphs) {
                Component styled = remoteStyledGlyphs.get(glyph);
                if (styled != null) {
                    SFMFontUtils.draw(graphics, font, styled, (int) glyph.x(), (int) glyph.y(), GLYPH, true);
                } else {
                    SFMFontUtils.draw(graphics, font, glyph.text(), (int) glyph.x(), (int) glyph.y(),
                            localSyntaxColours.getOrDefault(glyph, GLYPH), true);
                }
            }
        } finally {
            graphics.pose().popPose();
        }
    }
{% else %}
{% case minecraft_version %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
    private void renderGlyphs(GuiGraphicsExtractor guiGraphics) {
        Map<SFMDrawCanvasModel.CanvasGlyph, Integer> glyphColours = SFMDrawCanvasSyntaxHighlightingHelper.buildSyntaxHighlightColours(
                model().glyphs(),
                this.font.width(" "),
                this.font.lineHeight,
                GLYPH
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    private void renderGlyphs(
{% if targets.mc_1_21_1 %}
            GuiGraphics poseStack,
{% else %}
            PoseStack poseStack,
{% endif %}
            List<SFMDrawCanvasModel.CanvasGlyph> visibleGlyphs
    ) {
{% if targets.mc_1_21_1 %}
        poseStack.pose().pushPose();
{% else %}
        poseStack.pushPose();
{% endif %}
{% if targets.mc_1_21_1 %}
        poseStack.pose().translate(canvasToScreenX(0), canvasToScreenY(0), 0.0D);
{% else %}
        poseStack.translate(canvasToScreenX(0), canvasToScreenY(0), 0.0D);
{% endif %}
{% if targets.mc_1_21_1 %}
        poseStack.pose().scale((float) zoom, (float) zoom, 1.0F);
{% else %}
        poseStack.scale((float) zoom, (float) zoom, 1.0F);
{% endif %}
        MultiBufferSource.BufferSource buffer = MultiBufferSource.immediate(
                Tesselator.getInstance().getBuilder()
{% else %}
    private void renderGlyphs(GuiGraphics guiGraphics) {
        Map<SFMDrawCanvasModel.CanvasGlyph, Integer> glyphColours = SFMDrawCanvasSyntaxHighlightingHelper.buildSyntaxHighlightColours(
                model().glyphs(),
                this.font.width(" "),
                this.font.lineHeight,
                GLYPH
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
    private void renderGlyphs(GuiGraphics guiGraphics) {
        Map<SFMDrawCanvasModel.CanvasGlyph, Integer> glyphColours = SFMDrawCanvasSyntaxHighlightingHelper.buildSyntaxHighlightColours(
                model().glyphs(),
                this.font.width(" "),
                this.font.lineHeight,
                GLYPH
{% endcase %}
        );
{% case minecraft_version %}
{% when "26.1.2" %}
        for (SFMDrawCanvasModel.CanvasGlyph glyph : model().glyphs()) {
            guiGraphics.pose().pushMatrix();
            guiGraphics.pose().translate((float) canvasToScreenX(glyph.x()), (float) canvasToScreenY(glyph.y()));
            guiGraphics.pose().scale((float) zoom, (float) zoom);
            SFMFontUtils.draw(guiGraphics, this.font, glyph.text(), 0, 0, glyphColours.getOrDefault(glyph, GLYPH), true);
            guiGraphics.pose().popMatrix();
        }
    }
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
        for (SFMDrawCanvasModel.CanvasGlyph glyph : model().glyphs()) {
            guiGraphics.pose().pushPose();
            guiGraphics.pose().translate(canvasToScreenX(glyph.x()), canvasToScreenY(glyph.y()), 0.0D);
            guiGraphics.pose().scale((float) zoom, (float) zoom, 1.0F);
            SFMFontUtils.draw(guiGraphics, this.font, glyph.text(), 0, 0, glyphColours.getOrDefault(glyph, GLYPH), true);
            guiGraphics.pose().popPose();
        }
    }
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        var matrix = poseStack.last().pose();
        for (SFMDrawCanvasModel.CanvasGlyph glyph : visibleGlyphs) {
            Component styled = remoteStyledGlyphs.get(glyph);
            if (styled != null) {
                SFMFontUtils.drawInBatch(
                        styled,
                        this.font,
                        (int) glyph.x(),
                        (int) glyph.y(),
                        GLYPH,
                        true,
                        false,
                        matrix,
                        buffer
                );
            } else {
                SFMFontUtils.drawInBatch(
                        glyph.text(),
                        this.font,
                        (int) glyph.x(),
                        (int) glyph.y(),
                        localSyntaxColours.getOrDefault(glyph, GLYPH),
                        true,
                        false,
                        matrix,
                        buffer
                );
            }
        }
        buffer.endBatch();
{% if targets.mc_1_21_1 %}
        poseStack.pose().popPose();
{% else %}
        poseStack.popPose();
{% endif %}
    }

{% if features.dev_119 and features.dev_explorer_editor %}
    private void renderSymbolHoverUnderline(
{% if targets.mc_1_21_1 %}
            GuiGraphics poseStack,
{% else %}
            PoseStack poseStack,
{% endif %}
            List<SFMDrawCanvasModel.CanvasGlyph> visibleGlyphs
    ) {
        if (symbolHoverUnderline.isEmpty()) return;
        SFMSymbolHoverIdentity.TextGlyphRange range = symbolHoverUnderline.orElseThrow();
{% if features.dev_explorer_editor %}
        SFMDrawCanvasDocumentIndex index = model()
                .documentIndex(this.font.width(" "),
                this.font.lineHeight);
{% else %}
        SFMDrawCanvasDocumentIndex index = SFMDrawCanvasDocumentIndex.build(model().glyphs(), this.font.width(" "), this.font.lineHeight);
{% endif %}
        int start = Math.max(0, Math.min(range.glyphStart(), index.orderedGlyphs().size()));
        int end = Math.max(start, Math.min(range.glyphEnd(), index.orderedGlyphs().size()));
        for (SFMDrawCanvasModel.CanvasGlyph glyph : visibleGlyphs) {
            int ordinal = index.glyphOrdinalOrMinusOne(glyph);
            if (ordinal < start || ordinal >= end) continue;
            int left = (int) Math.floor(canvasToScreenX(glyph.x()));
            int right = (int) Math.ceil(canvasToScreenX(glyph.x() + glyph.width()));
            int bottom = (int) Math.ceil(canvasToScreenY(glyph.y() + this.font.lineHeight));
            fill(poseStack, left, bottom - 1, Math.max(left + 1, right), bottom, 0xFF60A5FA);
        }
    }
{% endif %}
{% else %}
        for (SFMDrawCanvasModel.CanvasGlyph glyph : model().glyphs()) {
            guiGraphics.pose().pushPose();
            guiGraphics.pose().translate(canvasToScreenX(glyph.x()), canvasToScreenY(glyph.y()), 0.0D);
            guiGraphics.pose().scale((float) zoom, (float) zoom, 1.0F);
            SFMFontUtils.draw(guiGraphics, this.font, glyph.text(), 0, 0, glyphColours.getOrDefault(glyph, GLYPH), true);
            guiGraphics.pose().popPose();
        }
    }
{% endif %}
{% endcase %}

{% endif %}

{% case minecraft_version %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
    private void renderGlyphBoundingBoxes(GuiGraphicsExtractor guiGraphics) {
        for (SFMDrawCanvasModel.CanvasGlyph glyph : model().glyphs()) {
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    private void renderGlyphBoundingBoxes(
{% if targets.mc_1_21_1 %}
            GuiGraphics poseStack,
{% else %}
            PoseStack poseStack,
{% endif %}
            List<SFMDrawCanvasModel.CanvasGlyph> visibleGlyphs
    ) {
        for (SFMDrawCanvasModel.CanvasGlyph glyph : visibleGlyphs) {
{% else %}
    private void renderGlyphBoundingBoxes(GuiGraphics guiGraphics) {
        for (SFMDrawCanvasModel.CanvasGlyph glyph : model().glyphs()) {
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
    private void renderGlyphBoundingBoxes(GuiGraphics guiGraphics) {
        for (SFMDrawCanvasModel.CanvasGlyph glyph : model().glyphs()) {
{% endcase %}
            int left = (int) Math.floor(canvasToScreenX(glyph.x()));
            int top = (int) Math.floor(canvasToScreenY(glyph.y()));
            int right = (int) Math.ceil(left + this.font.width(glyph.text()) * zoom);
            int bottom = (int) Math.ceil(top + this.font.lineHeight * zoom);
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            drawRectOutline(guiGraphics, left, top, Math.max(left + 1, right), Math.max(top + 1, bottom), GLYPH_BOUNDS);
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            drawRectOutline(poseStack, left, top, Math.max(left + 1, right), Math.max(top + 1, bottom), GLYPH_BOUNDS);
{% else %}
            drawRectOutline(guiGraphics, left, top, Math.max(left + 1, right), Math.max(top + 1, bottom), GLYPH_BOUNDS);
{% endif %}
{% endcase %}
        }
    }

{% case minecraft_version %}
{% when "1.19.4" %}
    @MCVersionDependentBehaviour
    private void renderGlyphSelectionHighlights(
{% if targets.mc_1_21_1 %}
            GuiGraphics poseStack,
{% else %}
            PoseStack poseStack,
{% endif %}
            List<SFMDrawCanvasModel.CanvasGlyph> visibleGlyphs
    ) {
        long startedNanos = System.nanoTime();
        long cursorFingerprint = cursorFingerprint();
        SelectionHighlightCache cached = selectionHighlightCache;
        List<CanvasRect> highlights;
        if (cached != null && cached.matches(
                model().contentRevision(),
                cursorFingerprint,
                visibleGlyphs,
                cameraX,
                cameraY,
                zoom,
                this.font.lineHeight
        )) {
            highlights = cached.highlights();
            performanceTracker.selectionGeometry(false, System.nanoTime() - startedNanos);
        } else {
            List<CanvasRect> mask = new ArrayList<>();
            for (SFMDrawCanvasModel.CanvasGlyph glyph : visibleGlyphs) {
                if (uniqueCursorInGlyphBounds(glyph) == null) {
                    continue;
                }
                mask.add(new CanvasRect(
                        canvasToScreenX(glyph.x()),
                        canvasToScreenY(glyph.y()),
                        canvasToScreenX(glyph.x() + glyph.width()),
                        canvasToScreenY(glyph.y() + this.font.lineHeight)
                ));
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
    @MCVersionDependentBehaviour
    private void renderGlyphSelectionHighlights(GuiGraphics guiGraphics) {
        List<CanvasRect> mask = new ArrayList<>();
        for (SFMDrawCanvasModel.CanvasGlyph glyph : model().glyphs()) {
            if (uniqueCursorInGlyphBounds(glyph) == null) {
                continue;
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
    private void renderGlyphSelectionHighlights(GuiGraphicsExtractor guiGraphics) {
        List<CanvasRect> mask = new ArrayList<>();
        for (SFMDrawCanvasModel.CanvasGlyph glyph : model().glyphs()) {
            if (uniqueCursorInGlyphBounds(glyph) == null) {
                continue;
{% when "1.19.2", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    private void renderGlyphSelectionHighlights(
{% if targets.mc_1_21_1 %}
            GuiGraphics poseStack,
{% else %}
            PoseStack poseStack,
{% endif %}
            List<SFMDrawCanvasModel.CanvasGlyph> visibleGlyphs
    ) {
        long startedNanos = System.nanoTime();
        long cursorFingerprint = cursorFingerprint();
        SelectionHighlightCache cached = selectionHighlightCache;
        List<CanvasRect> highlights;
        if (cached != null && cached.matches(
                model().contentRevision(),
                cursorFingerprint,
                visibleGlyphs,
                cameraX,
                cameraY,
                zoom,
                this.font.lineHeight
        )) {
            highlights = cached.highlights();
            performanceTracker.selectionGeometry(false, System.nanoTime() - startedNanos);
        } else {
            List<CanvasRect> mask = new ArrayList<>();
            for (SFMDrawCanvasModel.CanvasGlyph glyph : visibleGlyphs) {
                if (uniqueCursorInGlyphBounds(glyph) == null) {
                    continue;
                }
                mask.add(new CanvasRect(
                        canvasToScreenX(glyph.x()),
                        canvasToScreenY(glyph.y()),
                        canvasToScreenX(glyph.x() + glyph.width()),
                        canvasToScreenY(glyph.y() + this.font.lineHeight)
                ));
{% else %}
    @MCVersionDependentBehaviour
    private void renderGlyphSelectionHighlights(GuiGraphics guiGraphics) {
        List<CanvasRect> mask = new ArrayList<>();
        for (SFMDrawCanvasModel.CanvasGlyph glyph : model().glyphs()) {
            if (uniqueCursorInGlyphBounds(glyph) == null) {
                continue;
{% endif %}
{% endcase %}
            }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            highlights = List.copyOf(unionRects(mask));
            selectionHighlightCache = new SelectionHighlightCache(
                    model().contentRevision(),
                    cursorFingerprint,
                    visibleGlyphs,
                    cameraX,
                    cameraY,
                    zoom,
                    this.font.lineHeight,
                    highlights
            );
            performanceTracker.selectionGeometry(true, System.nanoTime() - startedNanos);
{% else %}
            mask.add(new CanvasRect(
                    canvasToScreenX(glyph.x()),
                    canvasToScreenY(glyph.y()),
                    canvasToScreenX(glyph.x() + glyph.width()),
                    canvasToScreenY(glyph.y() + this.font.lineHeight)
            ));
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            mask.add(new CanvasRect(
                    canvasToScreenX(glyph.x()),
                    canvasToScreenY(glyph.y()),
                    canvasToScreenX(glyph.x() + glyph.width()),
                    canvasToScreenY(glyph.y() + this.font.lineHeight)
            ));
{% endcase %}
        }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        for (CanvasRect rect : highlights) {
{% else %}
        for (CanvasRect rect : unionRects(mask)) {
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        for (CanvasRect rect : unionRects(mask)) {
{% endcase %}
            SFMScreenRenderUtils.renderHighlight(
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
                    guiGraphics,
                    Mth.floor(rect.left()),
                    Mth.floor(rect.top()),
                    Mth.ceil(Math.max(rect.left() + 1.0D, rect.right())),
                    Mth.ceil(Math.max(rect.top() + 1.0D, rect.bottom()))
{% when "1.19.4" %}
                    poseStack,
                    Mth.floor(rect.left()),
                    Mth.floor(rect.top()),
                    Mth.ceil(Math.max(rect.left() + 1.0D, rect.right())),
                    Mth.ceil(Math.max(rect.top() + 1.0D, rect.bottom()))
{% when "1.19.2", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
                    poseStack,
                    rect.left(),
                    rect.top(),
                    Math.max(rect.left() + 1.0D, rect.right()),
                    Math.max(rect.top() + 1.0D, rect.bottom())
{% else %}
                    guiGraphics,
                    Mth.floor(rect.left()),
                    Mth.floor(rect.top()),
                    Mth.ceil(Math.max(rect.left() + 1.0D, rect.right())),
                    Mth.ceil(Math.max(rect.top() + 1.0D, rect.bottom()))
{% endif %}
{% endcase %}
            );
        }
    }

{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    private long cursorFingerprint() {
        long value = 0xCBF29CE484222325L;
        for (SFMDrawCanvasModel.CanvasCursor cursor : model().cursors()) {
            value = mixFingerprint(value, Double.doubleToLongBits(cursor.x()));
            value = mixFingerprint(value, Double.doubleToLongBits(cursor.y()));
            value = mixFingerprint(value, cursor.color());
            value = mixFingerprint(value, cursor.active() ? 1L : 0L);
        }
        return mixFingerprint(value, model().focusedCursorIndex());
    }

    private static long mixFingerprint(long current, long value) {
        return (current ^ value) * 0x100000001B3L;
    }

{% else %}
{% endif %}
{% endcase %}
    static List<CanvasRect> unionRects(List<CanvasRect> sourceRects) {
        List<CanvasRect> rects = sourceRects
                .stream()
                .filter(rect -> !rect.isEmpty())
                .toList();
        if (rects.isEmpty()) {
            return List.of();
        }

        List<Double> xs = sortedDistinctEdges(rects, true);
        List<Double> ys = sortedDistinctEdges(rects, false);
        boolean[][] covered = new boolean[ys.size() - 1][xs.size() - 1];

        for (int yIndex = 0; yIndex < ys.size() - 1; yIndex++) {
            double top = ys.get(yIndex);
            double bottom = ys.get(yIndex + 1);
            for (int xIndex = 0; xIndex < xs.size() - 1; xIndex++) {
                double left = xs.get(xIndex);
                double right = xs.get(xIndex + 1);
                for (CanvasRect rect : rects) {
                    if (rect.covers(left, top, right, bottom)) {
                        covered[yIndex][xIndex] = true;
                        break;
                    }
                }
            }
        }

        // Partition by all source edges so the result covers exactly the union without overlapping highlights.
        List<CanvasRect> horizontalStrips = new ArrayList<>();
        for (int yIndex = 0; yIndex < ys.size() - 1; yIndex++) {
            int runStart = -1;
            for (int xIndex = 0; xIndex <= xs.size() - 1; xIndex++) {
                boolean cellCovered = xIndex < xs.size() - 1 && covered[yIndex][xIndex];
                if (cellCovered && runStart == -1) {
                    runStart = xIndex;
                } else if (!cellCovered && runStart != -1) {
                    horizontalStrips.add(new CanvasRect(
                            xs.get(runStart),
                            ys.get(yIndex),
                            xs.get(xIndex),
                            ys.get(yIndex + 1)
                    ));
                    runStart = -1;
                }
            }
        }
        return mergeVerticalStrips(horizontalStrips);
    }

    private static List<Double> sortedDistinctEdges(
            List<CanvasRect> rects,
            boolean horizontal
    ) {
        List<Double> edges = new ArrayList<>();
        for (CanvasRect rect : rects) {
            edges.add(horizontal ? rect.left() : rect.top());
            edges.add(horizontal ? rect.right() : rect.bottom());
        }
        return edges.stream().distinct().sorted().toList();
    }

    private static List<CanvasRect> mergeVerticalStrips(List<CanvasRect> strips) {
        List<CanvasRect> merged = new ArrayList<>();
        for (CanvasRect strip : strips) {
            boolean mergedIntoExisting = false;
            for (int i = 0; i < merged.size(); i++) {
                CanvasRect existing = merged.get(i);
                if (existing.left() == strip.left()
                    && existing.right() == strip.right()
                    && existing.bottom() == strip.top()) {
                    merged.set(i, new CanvasRect(existing.left(), existing.top(), existing.right(), strip.bottom()));
                    mergedIntoExisting = true;
                    break;
                }
            }
            if (!mergedIntoExisting) {
                merged.add(strip);
            }
        }
        return merged;
    }

{% case minecraft_version %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
    private void renderCursorTrail(GuiGraphicsExtractor guiGraphics) {
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
    private void renderCursorTrail(GuiGraphics guiGraphics) {
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if targets.mc_1_21_1 %}
    private void renderCursorTrail(GuiGraphics poseStack) {
{% else %}
    private void renderCursorTrail(PoseStack poseStack) {
{% endif %}
{% else %}
    private void renderCursorTrail(GuiGraphics guiGraphics) {
{% endif %}
{% endcase %}
        int count = cursorTrail.size();
        for (int i = 0; i < count; i++) {
            CanvasPoint point = cursorTrail.get(i);
            double age = count <= 1 ? 1.0D : (double) i / (double) (count - 1);
            int alpha = 32 + (int) Math.round(age * 176.0D);
            int color = (alpha << 24) | (CURSOR_TRAIL & 0x00FFFFFF);
            int screenX = (int) Math.round(canvasToScreenX(point.x()));
            int screenY = (int) Math.round(canvasToScreenY(point.y()));
            int size = Math.max(1, (int) Math.round(2.0D * zoom));
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            fill(poseStack, screenX - size, screenY - size, screenX + size + 1, screenY + size + 1, color);
{% else %}
            guiGraphics.fill( screenX - size, screenY - size, screenX + size + 1, screenY + size + 1, color);
        }
    }

    private void renderEmbeddedDocuments(GuiGraphics guiGraphics) {
        for (EmbeddedDocument document : embeddedDocuments) {
            renderEmbeddedDocument(guiGraphics, document);
        }
    }

    private void renderEmbeddedDocument(
            GuiGraphics guiGraphics,
            EmbeddedDocument document
    ) {
        int left = (int) Math.floor(canvasToScreenX(document.canvasX));
        int top = (int) Math.floor(canvasToScreenY(document.canvasY));
        int right = (int) Math.ceil(canvasToScreenX(document.canvasX + document.canvasWidth));
        int bottom = (int) Math.ceil(canvasToScreenY(document.canvasY + document.canvasHeight));
        if (right < 0 || bottom < 0 || left > this.width || top > this.height) {
            return;
        }

        guiGraphics.fill( left, top, right, bottom, EMBEDDED_DOCUMENT_BACKGROUND);
        drawRectOutline(guiGraphics, left, top, right, bottom, EMBEDDED_DOCUMENT_BORDER);
        int titleWidth = this.font.width(document.title);
        guiGraphics.fill( left, top - 14, Math.min(right, left + titleWidth + 12), top, PANEL_TAB_BACKGROUND);
        SFMFontUtils.draw(guiGraphics, this.font, Component.literal(document.title), left + 6, top - 11, HUD_TEXT, true);
        renderEmbeddedDocumentGlyphs(guiGraphics, document, left, top, right, bottom);
        renderEmbeddedDocumentHandles(guiGraphics, left, top, right, bottom);
    }

    private void renderEmbeddedDocumentGlyphs(
            GuiGraphics guiGraphics,
            EmbeddedDocument document,
            int left,
            int top,
            int right,
            int bottom
    ) {
        Map<SFMDrawCanvasModel.CanvasGlyph, Integer> glyphColours = SFMDrawCanvasSyntaxHighlightingHelper.buildAntlrGrammarHighlightColours(
                document.model.glyphs(),
                this.font.width(" "),
                this.font.lineHeight,
                GLYPH
        );
        double scale = document.contentZoom * zoom;
        for (SFMDrawCanvasModel.CanvasGlyph glyph : document.model.glyphs()) {
            double canvasX = document.canvasX + document.canvasWidth / 2.0D + (glyph.x() - document.cameraX) * document.contentZoom;
            double canvasY = document.canvasY + document.canvasHeight / 2.0D + (glyph.y() - document.cameraY) * document.contentZoom;
            double screenX = canvasToScreenX(canvasX);
            double screenY = canvasToScreenY(canvasY);
            if (screenX > right || screenX + glyph.width() * scale < left || screenY > bottom || screenY + this.font.lineHeight * scale < top) {
                continue;
            }
            guiGraphics.pose().pushPose();
            guiGraphics.pose().translate(screenX, screenY, 0.0D);
            guiGraphics.pose().scale((float) scale, (float) scale, 1.0F);
            SFMFontUtils.draw(guiGraphics, this.font, glyph.text(), 0, 0, glyphColours.getOrDefault(glyph, GLYPH), true);
            guiGraphics.pose().popPose();
        }
    }

    private void renderEmbeddedDocumentHandles(
            GuiGraphics guiGraphics,
            int left,
            int top,
            int right,
            int bottom
    ) {
        int handle = 5;
        guiGraphics.fill( left - handle, top - handle, left + handle, top + handle, EMBEDDED_DOCUMENT_HANDLE);
        guiGraphics.fill( right - handle, top - handle, right + handle, top + handle, EMBEDDED_DOCUMENT_HANDLE);
        guiGraphics.fill( left - handle, bottom - handle, left + handle, bottom + handle, EMBEDDED_DOCUMENT_HANDLE);
        guiGraphics.fill( right - handle, bottom - handle, right + handle, bottom + handle, EMBEDDED_DOCUMENT_HANDLE);
    }

    private void renderGrammarInsertDrag(
            GuiGraphics guiGraphics,
            int mouseX,
            int mouseY
    ) {
        drawDashedLine(
                guiGraphics,
                (int) Math.round(grammarInsertStartX),
                (int) Math.round(grammarInsertStartY),
                mouseX,
                mouseY,
                INSERT_DRAG_LINE
        );
        int previewWidth = Math.max(180, (int) Math.round(260.0D * zoom));
        int previewHeight = Math.max(100, (int) Math.round(160.0D * zoom));
        drawRectOutline(
                guiGraphics,
                mouseX,
                mouseY,
                mouseX + previewWidth,
                mouseY + previewHeight,
                INSERT_DRAG_LINE
        );
    }

    private void drawDashedLine(
            GuiGraphics guiGraphics,
            int startX,
            int startY,
            int endX,
            int endY,
            int color
    ) {
        double dx = endX - startX;
        double dy = endY - startY;
        double length = Math.sqrt(dx * dx + dy * dy);
        if (length <= 0.0D) {
            return;
        }
        int segments = Math.max(1, (int) (length / 6.0D));
        for (int i = 0; i <= segments; i += 2) {
            double t = (double) i / (double) segments;
            int x = (int) Math.round(startX + dx * t);
            int y = (int) Math.round(startY + dy * t);
            guiGraphics.fill( x - 1, y - 1, x + 2, y + 2, color);
{% endif %}
{% when "26.1.2" %}
            guiGraphics.fill( screenX - size, screenY - size, screenX + size + 1, screenY + size + 1, color);
        }
    }

    @MCVersionDependentBehaviour
    private void renderEmbeddedDocuments(GuiGraphicsExtractor guiGraphics) {
        for (EmbeddedDocument document : embeddedDocuments) {
            renderEmbeddedDocument(guiGraphics, document);
        }
    }

    @MCVersionDependentBehaviour
    private void renderEmbeddedDocument(
            GuiGraphicsExtractor guiGraphics,
            EmbeddedDocument document
    ) {
        int left = (int) Math.floor(canvasToScreenX(document.canvasX));
        int top = (int) Math.floor(canvasToScreenY(document.canvasY));
        int right = (int) Math.ceil(canvasToScreenX(document.canvasX + document.canvasWidth));
        int bottom = (int) Math.ceil(canvasToScreenY(document.canvasY + document.canvasHeight));
        if (right < 0 || bottom < 0 || left > this.width || top > this.height) {
            return;
        }

        guiGraphics.fill( left, top, right, bottom, EMBEDDED_DOCUMENT_BACKGROUND);
        drawRectOutline(guiGraphics, left, top, right, bottom, EMBEDDED_DOCUMENT_BORDER);
        int titleWidth = this.font.width(document.title);
        guiGraphics.fill( left, top - 14, Math.min(right, left + titleWidth + 12), top, PANEL_TAB_BACKGROUND);
        SFMFontUtils.draw(guiGraphics, this.font, Component.literal(document.title), left + 6, top - 11, HUD_TEXT, true);
        renderEmbeddedDocumentGlyphs(guiGraphics, document, left, top, right, bottom);
        renderEmbeddedDocumentHandles(guiGraphics, left, top, right, bottom);
    }

    @MCVersionDependentBehaviour
    private void renderEmbeddedDocumentGlyphs(
            GuiGraphicsExtractor guiGraphics,
            EmbeddedDocument document,
            int left,
            int top,
            int right,
            int bottom
    ) {
        Map<SFMDrawCanvasModel.CanvasGlyph, Integer> glyphColours = SFMDrawCanvasSyntaxHighlightingHelper.buildAntlrGrammarHighlightColours(
                document.model.glyphs(),
                this.font.width(" "),
                this.font.lineHeight,
                GLYPH
        );
        double scale = document.contentZoom * zoom;
        for (SFMDrawCanvasModel.CanvasGlyph glyph : document.model.glyphs()) {
            double canvasX = document.canvasX + document.canvasWidth / 2.0D + (glyph.x() - document.cameraX) * document.contentZoom;
            double canvasY = document.canvasY + document.canvasHeight / 2.0D + (glyph.y() - document.cameraY) * document.contentZoom;
            double screenX = canvasToScreenX(canvasX);
            double screenY = canvasToScreenY(canvasY);
            if (screenX > right || screenX + glyph.width() * scale < left || screenY > bottom || screenY + this.font.lineHeight * scale < top) {
                continue;
            }
            guiGraphics.pose().pushMatrix();
            guiGraphics.pose().translate((float) screenX, (float) screenY);
            guiGraphics.pose().scale((float) scale, (float) scale);
            SFMFontUtils.draw(guiGraphics, this.font, glyph.text(), 0, 0, glyphColours.getOrDefault(glyph, GLYPH), true);
            guiGraphics.pose().popMatrix();
        }
    }

    @MCVersionDependentBehaviour
    private void renderEmbeddedDocumentHandles(
            GuiGraphicsExtractor guiGraphics,
            int left,
            int top,
            int right,
            int bottom
    ) {
        int handle = 5;
        guiGraphics.fill( left - handle, top - handle, left + handle, top + handle, EMBEDDED_DOCUMENT_HANDLE);
        guiGraphics.fill( right - handle, top - handle, right + handle, top + handle, EMBEDDED_DOCUMENT_HANDLE);
        guiGraphics.fill( left - handle, bottom - handle, left + handle, bottom + handle, EMBEDDED_DOCUMENT_HANDLE);
        guiGraphics.fill( right - handle, bottom - handle, right + handle, bottom + handle, EMBEDDED_DOCUMENT_HANDLE);
    }

    @MCVersionDependentBehaviour
    private void renderGrammarInsertDrag(
            GuiGraphicsExtractor guiGraphics,
            int mouseX,
            int mouseY
    ) {
        drawDashedLine(
                guiGraphics,
                (int) Math.round(grammarInsertStartX),
                (int) Math.round(grammarInsertStartY),
                mouseX,
                mouseY,
                INSERT_DRAG_LINE
        );
        int previewWidth = Math.max(180, (int) Math.round(260.0D * zoom));
        int previewHeight = Math.max(100, (int) Math.round(160.0D * zoom));
        drawRectOutline(
                guiGraphics,
                mouseX,
                mouseY,
                mouseX + previewWidth,
                mouseY + previewHeight,
                INSERT_DRAG_LINE
        );
    }

    @MCVersionDependentBehaviour
    private void drawDashedLine(
            GuiGraphicsExtractor guiGraphics,
            int startX,
            int startY,
            int endX,
            int endY,
            int color
    ) {
        double dx = endX - startX;
        double dy = endY - startY;
        double length = Math.sqrt(dx * dx + dy * dy);
        if (length <= 0.0D) {
            return;
        }
        int segments = Math.max(1, (int) (length / 6.0D));
        for (int i = 0; i <= segments; i += 2) {
            double t = (double) i / (double) segments;
            int x = (int) Math.round(startX + dx * t);
            int y = (int) Math.round(startY + dy * t);
            guiGraphics.fill( x - 1, y - 1, x + 2, y + 2, color);
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
            guiGraphics.fill( screenX - size, screenY - size, screenX + size + 1, screenY + size + 1, color);
        }
    }

    private void renderEmbeddedDocuments(GuiGraphics guiGraphics) {
        for (EmbeddedDocument document : embeddedDocuments) {
            renderEmbeddedDocument(guiGraphics, document);
        }
    }

    private void renderEmbeddedDocument(
            GuiGraphics guiGraphics,
            EmbeddedDocument document
    ) {
        int left = (int) Math.floor(canvasToScreenX(document.canvasX));
        int top = (int) Math.floor(canvasToScreenY(document.canvasY));
        int right = (int) Math.ceil(canvasToScreenX(document.canvasX + document.canvasWidth));
        int bottom = (int) Math.ceil(canvasToScreenY(document.canvasY + document.canvasHeight));
        if (right < 0 || bottom < 0 || left > this.width || top > this.height) {
            return;
        }

        guiGraphics.fill( left, top, right, bottom, EMBEDDED_DOCUMENT_BACKGROUND);
        drawRectOutline(guiGraphics, left, top, right, bottom, EMBEDDED_DOCUMENT_BORDER);
        int titleWidth = this.font.width(document.title);
        guiGraphics.fill( left, top - 14, Math.min(right, left + titleWidth + 12), top, PANEL_TAB_BACKGROUND);
        SFMFontUtils.draw(guiGraphics, this.font, Component.literal(document.title), left + 6, top - 11, HUD_TEXT, true);
        renderEmbeddedDocumentGlyphs(guiGraphics, document, left, top, right, bottom);
        renderEmbeddedDocumentHandles(guiGraphics, left, top, right, bottom);
    }

    private void renderEmbeddedDocumentGlyphs(
            GuiGraphics guiGraphics,
            EmbeddedDocument document,
            int left,
            int top,
            int right,
            int bottom
    ) {
        Map<SFMDrawCanvasModel.CanvasGlyph, Integer> glyphColours = SFMDrawCanvasSyntaxHighlightingHelper.buildAntlrGrammarHighlightColours(
                document.model.glyphs(),
                this.font.width(" "),
                this.font.lineHeight,
                GLYPH
        );
        double scale = document.contentZoom * zoom;
        for (SFMDrawCanvasModel.CanvasGlyph glyph : document.model.glyphs()) {
            double canvasX = document.canvasX + document.canvasWidth / 2.0D + (glyph.x() - document.cameraX) * document.contentZoom;
            double canvasY = document.canvasY + document.canvasHeight / 2.0D + (glyph.y() - document.cameraY) * document.contentZoom;
            double screenX = canvasToScreenX(canvasX);
            double screenY = canvasToScreenY(canvasY);
            if (screenX > right || screenX + glyph.width() * scale < left || screenY > bottom || screenY + this.font.lineHeight * scale < top) {
                continue;
            }
            guiGraphics.pose().pushPose();
            guiGraphics.pose().translate(screenX, screenY, 0.0D);
            guiGraphics.pose().scale((float) scale, (float) scale, 1.0F);
            SFMFontUtils.draw(guiGraphics, this.font, glyph.text(), 0, 0, glyphColours.getOrDefault(glyph, GLYPH), true);
            guiGraphics.pose().popPose();
        }
    }

    private void renderEmbeddedDocumentHandles(
            GuiGraphics guiGraphics,
            int left,
            int top,
            int right,
            int bottom
    ) {
        int handle = 5;
        guiGraphics.fill( left - handle, top - handle, left + handle, top + handle, EMBEDDED_DOCUMENT_HANDLE);
        guiGraphics.fill( right - handle, top - handle, right + handle, top + handle, EMBEDDED_DOCUMENT_HANDLE);
        guiGraphics.fill( left - handle, bottom - handle, left + handle, bottom + handle, EMBEDDED_DOCUMENT_HANDLE);
        guiGraphics.fill( right - handle, bottom - handle, right + handle, bottom + handle, EMBEDDED_DOCUMENT_HANDLE);
    }

    private void renderGrammarInsertDrag(
            GuiGraphics guiGraphics,
            int mouseX,
            int mouseY
    ) {
        drawDashedLine(
                guiGraphics,
                (int) Math.round(grammarInsertStartX),
                (int) Math.round(grammarInsertStartY),
                mouseX,
                mouseY,
                INSERT_DRAG_LINE
        );
        int previewWidth = Math.max(180, (int) Math.round(260.0D * zoom));
        int previewHeight = Math.max(100, (int) Math.round(160.0D * zoom));
        drawRectOutline(
                guiGraphics,
                mouseX,
                mouseY,
                mouseX + previewWidth,
                mouseY + previewHeight,
                INSERT_DRAG_LINE
        );
    }

    private void drawDashedLine(
            GuiGraphics guiGraphics,
            int startX,
            int startY,
            int endX,
            int endY,
            int color
    ) {
        double dx = endX - startX;
        double dy = endY - startY;
        double length = Math.sqrt(dx * dx + dy * dy);
        if (length <= 0.0D) {
            return;
        }
        int segments = Math.max(1, (int) (length / 6.0D));
        for (int i = 0; i <= segments; i += 2) {
            double t = (double) i / (double) segments;
            int x = (int) Math.round(startX + dx * t);
            int y = (int) Math.round(startY + dy * t);
            guiGraphics.fill( x - 1, y - 1, x + 2, y + 2, color);
{% endcase %}
        }
    }

{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
{% endcase %}
    private void drawRectOutline(
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
            GuiGraphics guiGraphics,
{% when "26.1.2" %}
            GuiGraphicsExtractor guiGraphics,
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if targets.mc_1_21_1 %}
            GuiGraphics poseStack,
{% else %}
            PoseStack poseStack,
{% endif %}
{% else %}
            GuiGraphics guiGraphics,
{% endif %}
{% endcase %}
            int left,
            int top,
            int right,
            int bottom,
            int color
    ) {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        fill(poseStack, left, top, right, top + 1, color);
        fill(poseStack, left, bottom - 1, right, bottom, color);
        fill(poseStack, left, top, left + 1, bottom, color);
        fill(poseStack, right - 1, top, right, bottom, color);
{% else %}
        guiGraphics.fill( left, top, right, top + 1, color);
        guiGraphics.fill( left, bottom - 1, right, bottom, color);
        guiGraphics.fill( left, top, left + 1, bottom, color);
        guiGraphics.fill( right - 1, top, right, bottom, color);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        guiGraphics.fill( left, top, right, top + 1, color);
        guiGraphics.fill( left, bottom - 1, right, bottom, color);
        guiGraphics.fill( left, top, left + 1, bottom, color);
        guiGraphics.fill( right - 1, top, right, bottom, color);
{% endcase %}
    }

{% case minecraft_version %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
    private void renderCanvasCursor(GuiGraphicsExtractor guiGraphics) {
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
    private void renderCanvasCursor(GuiGraphics guiGraphics) {
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if targets.mc_1_21_1 %}
    private void renderCanvasCursor(GuiGraphics poseStack) {
{% else %}
    private void renderCanvasCursor(PoseStack poseStack) {
{% endif %}
{% else %}
    private void renderCanvasCursor(GuiGraphics guiGraphics) {
{% endif %}
{% endcase %}
        for (int i = 0; i < model().cursors().size(); i++) {
            SFMDrawCanvasModel.CanvasCursor cursor = model().cursors().get(i);
            if (!hideSelection && isUniqueCursorInAnyGlyphBounds(cursor)) {
                continue;
            }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            renderCanvasCursor(guiGraphics, cursor, i == model().focusedCursorIndex());
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            renderCanvasCursor(poseStack, cursor, i == model().focusedCursorIndex());
{% else %}
            renderCanvasCursor(guiGraphics, cursor, i == model().focusedCursorIndex());
{% endif %}
{% endcase %}
        }
    }

{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
{% endcase %}
    private void renderCanvasCursor(
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
            GuiGraphics guiGraphics,
{% when "26.1.2" %}
            GuiGraphicsExtractor guiGraphics,
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if targets.mc_1_21_1 %}
            GuiGraphics poseStack,
{% else %}
            PoseStack poseStack,
{% endif %}
{% else %}
            GuiGraphics guiGraphics,
{% endif %}
{% endcase %}
            SFMDrawCanvasModel.CanvasCursor cursor,
            boolean focused
    ) {
        int mouseX = (int) Math.round(canvasToScreenX(cursor.x()));
        int mouseY = (int) Math.round(canvasToScreenY(cursor.y()));
        int size = panning ? 8 : 6;
        int cursorSize = cursor.active() ? size + 2 : size;
        if (focused) {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            SFMGuiCrosshair.draw(poseStack, mouseX, mouseY, cursorSize + 2, focusedCursorOutlineColor(cursor.color()));
{% else %}
            drawCrosshair(guiGraphics, mouseX, mouseY, cursorSize + 2, focusedCursorOutlineColor(cursor.color()));
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            drawCrosshair(guiGraphics, mouseX, mouseY, cursorSize + 2, focusedCursorOutlineColor(cursor.color()));
{% endcase %}
        }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        SFMGuiCrosshair.draw(poseStack, mouseX, mouseY, cursorSize, cursor.active() ? cursor.color() : inactiveCursorColor(cursor.color()));
{% else %}
        drawCrosshair(guiGraphics, mouseX, mouseY, cursorSize, cursor.active() ? cursor.color() : inactiveCursorColor(cursor.color()));
    }

    private void drawCrosshair(
            GuiGraphics guiGraphics,
            int mouseX,
            int mouseY,
            int size,
            int color
    ) {
        guiGraphics.fill( mouseX - size, mouseY, mouseX - 2, mouseY + 1, color);
        guiGraphics.fill( mouseX + 3, mouseY, mouseX + size + 1, mouseY + 1, color);
        guiGraphics.fill( mouseX, mouseY - size, mouseX + 1, mouseY - 2, color);
        guiGraphics.fill( mouseX, mouseY + 3, mouseX + 1, mouseY + size + 1, color);
        guiGraphics.fill( mouseX, mouseY, mouseX + 1, mouseY + 1, color);
{% endif %}
{% when "26.1.2" %}
        drawCrosshair(guiGraphics, mouseX, mouseY, cursorSize, cursor.active() ? cursor.color() : inactiveCursorColor(cursor.color()));
    }

    @MCVersionDependentBehaviour
    private void drawCrosshair(
            GuiGraphicsExtractor guiGraphics,
            int mouseX,
            int mouseY,
            int size,
            int color
    ) {
        guiGraphics.fill( mouseX - size, mouseY, mouseX - 2, mouseY + 1, color);
        guiGraphics.fill( mouseX + 3, mouseY, mouseX + size + 1, mouseY + 1, color);
        guiGraphics.fill( mouseX, mouseY - size, mouseX + 1, mouseY - 2, color);
        guiGraphics.fill( mouseX, mouseY + 3, mouseX + 1, mouseY + size + 1, color);
        guiGraphics.fill( mouseX, mouseY, mouseX + 1, mouseY + 1, color);
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
        drawCrosshair(guiGraphics, mouseX, mouseY, cursorSize, cursor.active() ? cursor.color() : inactiveCursorColor(cursor.color()));
    }

    private void drawCrosshair(
            GuiGraphics guiGraphics,
            int mouseX,
            int mouseY,
            int size,
            int color
    ) {
        guiGraphics.fill( mouseX - size, mouseY, mouseX - 2, mouseY + 1, color);
        guiGraphics.fill( mouseX + 3, mouseY, mouseX + size + 1, mouseY + 1, color);
        guiGraphics.fill( mouseX, mouseY - size, mouseX + 1, mouseY - 2, color);
        guiGraphics.fill( mouseX, mouseY + 3, mouseX + 1, mouseY + size + 1, color);
        guiGraphics.fill( mouseX, mouseY, mouseX + 1, mouseY + 1, color);
{% endcase %}
    }

    private int inactiveCursorColor(int color) {
        return 0x88000000 | (color & 0x00FFFFFF);
    }

    private int focusedCursorOutlineColor(int color) {
        int red = Math.min(255, ((color >> 16) & 0xFF) + 56);
        int green = Math.min(255, ((color >> 8) & 0xFF) + 56);
        int blue = Math.min(255, (color & 0xFF) + 56);
        return 0xFF000000 | (red << 16) | (green << 8) | blue;
    }

    private SFMDrawCanvasModel.CanvasCursor uniqueCursorInGlyphBounds(SFMDrawCanvasModel.CanvasGlyph glyph) {
        return uniqueCursorInGlyphBounds(model(), glyph);
    }

    private SFMDrawCanvasModel.CanvasCursor uniqueCursorInGlyphBounds(
            SFMDrawCanvasModel sourceModel,
            SFMDrawCanvasModel.CanvasGlyph glyph
    ) {
        SFMDrawCanvasModel.CanvasCursor selected = null;
        for (SFMDrawCanvasModel.CanvasCursor cursor : sourceModel.cursors()) {
            if (!cursorInGlyphBounds(cursor, glyph)) {
                continue;
            }
            if (selected != null) {
                return null;
            }
            selected = cursor;
        }
        return selected;
    }

    private boolean isUniqueCursorInAnyGlyphBounds(SFMDrawCanvasModel.CanvasCursor cursor) {
        return isUniqueCursorInAnyGlyphBounds(model(), cursor);
    }

    private boolean isUniqueCursorInAnyGlyphBounds(
            SFMDrawCanvasModel sourceModel,
            SFMDrawCanvasModel.CanvasCursor cursor
    ) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        for (SFMDrawCanvasModel.CanvasGlyph glyph : sourceModel.glyphs()) {
            if (uniqueCursorInGlyphBounds(sourceModel, glyph) == cursor) {
                return true;
            }
        }
        return false;
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor %}
        return sourceModel.documentIndex(this.font.width(" "), this.font.lineHeight)
{% else %}
        return SFMDrawCanvasDocumentIndex.build(sourceModel.glyphs(), this.font.width(" "), this.font.lineHeight)
{% endif %}
                .glyphAt(cursor.x(), cursor.y())
                .map(glyph -> uniqueCursorInGlyphBounds(sourceModel, glyph) == cursor)
                .orElse(false);
{% else %}
        for (SFMDrawCanvasModel.CanvasGlyph glyph : sourceModel.glyphs()) {
            if (uniqueCursorInGlyphBounds(sourceModel, glyph) == cursor) {
                return true;
            }
        }
        return false;
{% endif %}
{% endcase %}
    }

    private boolean cursorInGlyphBounds(
            SFMDrawCanvasModel.CanvasCursor cursor,
            SFMDrawCanvasModel.CanvasGlyph glyph
    ) {
        return cursor.x() >= glyph.x()
               && cursor.x() < glyph.x() + glyph.width()
               && cursor.y() >= glyph.y()
               && cursor.y() < glyph.y() + this.font.lineHeight;
    }

    private void rememberCursorPosition() {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        contextGeneration = incrementGeneration(contextGeneration);
{% else %}
{% endif %}
{% endcase %}
        if (!showCursorTrail && cursorTrail.isEmpty()) {
            return;
        }
        if (!cursorTrail.isEmpty()) {
            CanvasPoint previous = cursorTrail.get(cursorTrail.size() - 1);
            double dx = model().cursorCanvasX() - previous.x();
            double dy = model().cursorCanvasY() - previous.y();
            if (dx * dx + dy * dy < CURSOR_TRAIL_MIN_DISTANCE * CURSOR_TRAIL_MIN_DISTANCE) {
                return;
            }
        }
        cursorTrail.add(new CanvasPoint(model().cursorCanvasX(), model().cursorCanvasY()));
        while (cursorTrail.size() > CURSOR_TRAIL_LIMIT) {
            cursorTrail.remove(0);
        }
    }

{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    private static long incrementGeneration(long value) {
        return value == Long.MAX_VALUE ? value : value + 1;
    }

{% else %}
{% endif %}
{% endcase %}
    private void insertLineBreak() {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor %}
        if (replaceExactSelectionText("\n", false)) return;
{% endif %}
{% else %}
{% endif %}
{% endcase %}
        model().insertLineBreak(this.font.lineHeight);
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        documentChanged();
{% else %}
{% endif %}
{% endcase %}
        rememberCursorPosition();
    }

    private void pasteClipboardText() {
        String clipboardContents;
        try {
            clipboardContents = Minecraft.getInstance().keyboardHandler.getClipboard();
        } catch (Throwable ignored) {
            return;
        }
        if (clipboardContents.isEmpty()) {
            return;
        }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor %}
        if (replaceExactSelectionText(clipboardContents, false)) return;
{% endif %}
{% else %}
{% endif %}
{% endcase %}
        model().pasteText(clipboardContents, text -> this.font.width(text), this.font.lineHeight);
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        documentChanged();
{% else %}
{% endif %}
{% endcase %}
        rememberCursorPosition();
    }

{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
    private void copyCanvasTextToClipboard() {
        try {
            Minecraft.getInstance().keyboardHandler.setClipboard(model().copyableText(this.font.width(" "), this.font.lineHeight));
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor %}
    private void rememberHistoryLayout(String text) {
        if (text.length() > 32768) return;
        historyLayouts.remove(text);
        historyLayouts.put(text, List.copyOf(model().glyphs()));
        while (historyLayouts.size() > 16 || historyLayouts.values().stream().mapToInt(List::size).sum() > 131072) {
            historyLayouts.remove(historyLayouts.keySet().iterator().next());
        }
    }
{% endif %}

    /** True means handled, including a refused edit. Never fall through and insert after a refusal. */
{% if features.dev_explorer_editor %}
    private boolean replaceExactSelectionText(String replacement, boolean requireNonEmpty) {
        var publication = currentExactDocumentSelectionPublication();
        if (publication.isEmpty() || publication.orElseThrow().selections().isEmpty()) return false;
        var exact = publication.orElseThrow();
        if (requireNonEmpty && exact.selections().stream().allMatch(SFMTextDocumentSelection::collapsed)) return false;
        try {
            var edit = ca.teamdman.sfm.client.screen.text_editor.SFMTextCanvasEdit.replace(exact.coordinateText(),
{% if features.dev_explorer_editor %}
                    model().documentIndex(font.width(" "), font.lineHeight), exact.selections(), replacement,
{% else %}
                    SFMDrawCanvasDocumentIndex.build(model().glyphs(), font.width(" "), font.lineHeight), exact.selections(), replacement,
{% endif %}
                    font::width, font.width(" "), font.lineHeight);
            rememberHistoryLayout(exact.coordinateText());
            model().replaceGlyphs(edit.glyphs());
            exactEditedText = edit.text();
            exactEditedRevision = model().contentRevision();
            documentChanged();
            applyExactSelections(edit.text(), edit.selections());
            rememberHistoryLayout(edit.text());
            saveDiagnostic = Optional.empty();
        } catch (IllegalArgumentException failure) {
            saveDiagnostic = Optional.of(Component.literal(ca.teamdman.sfm.client.search.SFMExplorerSearchText.value(
                    ca.teamdman.sfm.client.search.SFMTextEditorSearchText.EDIT_FAILED, failure.getMessage())));
        }
        return true;
    }
{% endif %}

    private void documentChanged() {
{% if features.dev_explorer_editor and features.dev_119 %}
        pointerSelectionGesture = null;
{% endif %}
        documentGeneration = incrementGeneration(documentGeneration);
        clearRemoteSyntaxStyles();
        syntaxPresentationEvidence = Optional.empty();
        refreshLocalSyntaxColours();
{% if features.dev_explorer_editor %}
        requestRemoteSyntaxStyles();
{% endif %}
    }

    private void refreshLocalSyntaxColours() {
        long startedNanos = System.nanoTime();
        try {
{% if features.dev_explorer_editor %}
            if (!documentLanguage().usesLocalSfmlHighlighting()) {
                localSyntaxColours = Map.of();
{% if features.dev_explorer_editor %}
                if (ca.teamdman.sfm.client.syntax.SFMLocalLexicalStyles.supports(documentLanguage().id())) {
                    String text = pointerCoordinateText();
                    var spans = ca.teamdman.sfm.client.syntax.SFMLocalLexicalStyles.highlight(documentLanguage().id(), text);
                    setSourceMappedSyntaxStyles(text, spans);
                }
{% endif %}
                return;
            }
{% endif %}
            localSyntaxColours = SFMDrawCanvasSyntaxHighlightingHelper.buildSyntaxHighlightColours(
                    model().glyphs(),
                    this.font.width(" "),
                    this.font.lineHeight,
                    GLYPH
            );
        } finally {
            performanceTracker.styleProjection(System.nanoTime() - startedNanos);
        }
    }

{% if features.dev_explorer_editor %}
    private SFMTextDocumentLanguage documentLanguage() {
        return openContext == null
                ? SFMTextDocumentLanguage.sfml()
                : openContext.documentSnapshot()
                        .map(SFMTextDocumentSnapshot::language)
                        .orElseGet(SFMTextDocumentLanguage::sfml);
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private void ensureRemoteSyntaxHighlighting() {
        if (documentLanguage().remoteWorkerLanguage().isEmpty()) {
            if (documentLanguage().highlighting() == SFMTextDocumentLanguage.Highlighting.NEUTRAL
                    && !Set.of("text", "diff").contains(documentLanguage().id()))
                setSyntaxStatus(documentLanguage().id() + " syntax highlighting: no provider registered");
            return;
        }
        if (syntaxSession == null) {
            syntaxSession = new SFMTextEditorSyntaxSession(
                    syntaxOriginId,
                    SFMSyntaxHighlightRuntime.get(),
                    runnable -> Minecraft.getInstance().execute(runnable),
                    this::publishRemoteSyntaxStyles,
                    this::publishRemoteSyntaxFailure
            );
        }
{% if features.dev_explorer_editor %}
        requestRemoteSyntaxStyles();
{% endif %}
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private void requestRemoteSyntaxStyles() {
        Optional<String> remoteLanguage = documentLanguage().remoteWorkerLanguage();
        if (remoteLanguage.isEmpty() || syntaxSession == null
                || lastRequestedSyntaxGeneration == documentGeneration) return;
        String source = getCurrentText();
        syntaxRequestStartedNanos = System.nanoTime();
        setSyntaxStatus(remoteLanguage.orElseThrow() + " syntax highlighting: loading…");
        try {
            syntaxSession.request(documentGeneration, remoteLanguage.orElseThrow(), source);
            performanceTracker.syntaxWorkerSubmitted();
            lastRequestedSyntaxGeneration = documentGeneration;
        } catch (RuntimeException failure) {
            publishRemoteSyntaxFailure(failure);
        }
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private void publishRemoteSyntaxStyles(SFMTextEditorSyntaxSession.Publication publication) {
        if (syntaxSession == null
                || publication.request().originGeneration() != documentGeneration
                || !publication.request().source().equals(getCurrentText())) return;
        SFMSyntaxHighlightResult result = publication.result();
        if (result.outcome() != SFMSyntaxHighlightResult.Outcome.HIGHLIGHTED) {
            clearRemoteSyntaxStyles();
            syntaxDiagnostic = Optional.of(Component.literal(
                    publication.request().language() + " syntax highlighting unavailable: "
                            + result.outcome().wireName()
            ));
            return;
        }
        try {
            List<SFMDrawCanvasRemoteSyntaxStyles.FormattingSpan> spans = result.spans().stream()
                    .map(span -> new SFMDrawCanvasRemoteSyntaxStyles.FormattingSpan(
                            Math.toIntExact(span.startByte()),
                            Math.toIntExact(span.endByte()),
                            SFMDrawCanvasRemoteSyntaxStyles.parseFormattingNames(span.chatFormatting())
                    ))
                    .toList();
            long projectionStartedNanos = System.nanoTime();
            try {
                setRemoteSyntaxStyles(SFMDrawCanvasRemoteSyntaxStyles.project(
                        model().glyphs(),
                        this.font.width(" "),
                        this.font.lineHeight,
                        publication.request().source(),
                        spans
                ));
            } finally {
                performanceTracker.styleProjection(System.nanoTime() - projectionStartedNanos);
            }
            syntaxDiagnostic = Optional.empty();
            Set<String> tags = result.spans().stream()
                    .map(SFMSyntaxHighlightResult.Span::arboriumTag)
                    .collect(Collectors.toUnmodifiableSet());
            Set<String> formatting = result.spans().stream()
                    .flatMap(span -> span.chatFormatting().stream())
                    .collect(Collectors.toUnmodifiableSet());
            syntaxPresentationEvidence = Optional.of(new SyntaxPresentationEvidence(
                    publication.request().requestId(),
                    publication.request().requestGeneration(),
                    publication.request().originGeneration(),
                    publication.request().sourceSha256(),
                    result.parserFingerprint(),
                    result.formattingSchema(),
                    result.spans().size(),
                    tags.size(),
                    formatting.size(),
                    result.cache().status().wireName(),
                    result.elapsedMicros(),
                    Math.max(0L, (System.nanoTime() - syntaxRequestStartedNanos) / 1_000L)
            ));
        } catch (RuntimeException invalid) {
            clearRemoteSyntaxStyles();
            syntaxPresentationEvidence = Optional.empty();
            publishRemoteSyntaxFailure(invalid);
        }
    }
{% endif %}

{% if features.dev_explorer_editor %}
    private void publishRemoteSyntaxFailure(Throwable failure) {
        clearRemoteSyntaxStyles();
        syntaxPresentationEvidence = Optional.empty();
        Throwable current = failure;
        while ((current instanceof java.util.concurrent.CompletionException
                || current instanceof java.util.concurrent.ExecutionException)
                && current.getCause() != null) current = current.getCause();
        String detail = current.getMessage();
        if (detail == null || detail.isBlank()) detail = current.getClass().getSimpleName();
        if (detail.length() > 160) detail = detail.substring(0, 160);
        syntaxDiagnostic = Optional.of(Component.literal(
                documentLanguage().id() + " syntax highlighting unavailable: " + detail
        ));
    }
{% endif %}

    private void setRemoteSyntaxStyles(
            Map<SFMDrawCanvasModel.CanvasGlyph, List<ChatFormatting>> styles
    ) {
        remoteStyledGlyphs = SFMDrawCanvasRemoteSyntaxStyles.styledGlyphs(styles);
    }

    private void clearRemoteSyntaxStyles() {
        remoteStyledGlyphs = Map.of();
    }

    /** Shared source/diff status affordance; empty means the current projection is ready. */
    public void setSyntaxStatus(String message) {
        syntaxDiagnostic = message.isBlank() ? Optional.empty() : Optional.of(Component.literal(message));
    }

{% if targets.mc_1_21_1 %}
    private void renderSyntaxDiagnostic(GuiGraphics poseStack) {
{% else %}
    private void renderSyntaxDiagnostic(PoseStack poseStack) {
{% endif %}
        if (syntaxDiagnostic.isEmpty()) return;
        int maximumWidth = Math.max(0, this.width - 16);
        if (maximumWidth <= 0) return;
        String rendered = this.font.plainSubstrByWidth(syntaxDiagnostic.orElseThrow().getString(), maximumWidth);
        SFMFontUtils.draw(
                poseStack,
                this.font,
                rendered,
                8,
                Math.max(2, this.height - 38),
                0xFFFFAA00,
                true
        );
    }

    public Optional<SyntaxPresentationEvidence> syntaxPresentationEvidence() {
        return syntaxPresentationEvidence;
    }

    public record SyntaxPresentationEvidence(
            long requestId,
            long requestGeneration,
            long originGeneration,
            String sourceSha256,
            String parserFingerprint,
            String formattingSchema,
            int spanCount,
            int distinctTagCount,
            int distinctFormattingCount,
            String cacheStatus,
            long rustElapsedMicros,
            long queryToVisibleMicros
    ) {
    }

    @Override
    public void removed() {
{% if features.dev_explorer_editor %}
        if (syntaxSession != null) {
            syntaxSession.close();
            syntaxSession = null;
            lastRequestedSyntaxGeneration = 0;
        }
{% endif %}
        super.removed();
    }

    private void copyCanvasTextToClipboard() {
{% if features.dev_119 and features.dev_explorer_editor %}
        if (splitCanvas != null) {
            copyCanvasText(splitCanvas.selection().text());
            return;
        }
{% endif %}
        try {
{% if features.dev_explorer_editor %}
            var exact = currentExactDocumentSelectionPublication();
            if (exact.isPresent()) {
                var publication = exact.orElseThrow();
                byte[] bytes = publication.coordinateText().getBytes(java.nio.charset.StandardCharsets.UTF_8);
                var selected = new ArrayList<String>();
                for (var selection : publication.selections()) {
                    var range = selection.orderedRange();
                    int start = Math.toIntExact(range.start().byteOffset());
                    int end = Math.toIntExact(range.end().byteOffset());
                    if (start < end) selected.add(new String(bytes, start, end - start, java.nio.charset.StandardCharsets.UTF_8));
                }
                if (!selected.isEmpty()) {
                    copyCanvasText(String.join("\n", selected));
                    return;
                }
            }
{% endif %}
            copyCanvasText(model().copyableText(this.font.width(" "), this.font.lineHeight));
{% else %}
    private void copyCanvasTextToClipboard() {
        try {
            Minecraft.getInstance().keyboardHandler.setClipboard(model().copyableText(this.font.width(" "), this.font.lineHeight));
{% endif %}
{% endcase %}
        } catch (Throwable ignored) {
        }
    }

{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    private static void copyCanvasText(String text) {
        Minecraft minecraft = Minecraft.getInstance();
        minecraft.keyboardHandler.setClipboard(text);
{% if features.dev_119 %}
        if (!text.isEmpty() && minecraft.screen instanceof
                ca.teamdman.sfm.client.screen.workspace.SFMScreenMultiplexer workspace) {
            workspace.showClipboardCopyConfirmation(TEXT_EDITOR_V3_COPIED_SELECTION.getComponent());
        }
{% endif %}
    }

{% else %}
{% endif %}
{% endcase %}
    private void rememberInputEvent(String event) {
        inputEvents.add(event);
        while (inputEvents.size() > INPUT_LOG_LIMIT) {
            inputEvents.remove(0);
        }
    }

{% case minecraft_version %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
    private void renderHud(GuiGraphicsExtractor guiGraphics) {
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
    private void renderHud(GuiGraphics guiGraphics) {
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if targets.mc_1_21_1 %}
    private void renderHud(GuiGraphics poseStack) {
{% else %}
    private void renderHud(PoseStack poseStack) {
{% endif %}
{% else %}
    private void renderHud(GuiGraphics guiGraphics) {
{% endif %}
{% endcase %}
        int left = 8;
        int top = diagnosticControlsVisible ? 104 : 8;
        int right = 226;
        int bottom = 48;
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        fill(poseStack, left, top, right, bottom, HUD_BACKGROUND);
        fill(poseStack, left, top, right, top + 1, HUD_BORDER);
        fill(poseStack, left, bottom - 1, right, bottom, HUD_BORDER);
        fill(poseStack, left, top, left + 1, bottom, HUD_BORDER);
        fill(poseStack, right - 1, top, right, bottom, HUD_BORDER);
{% else %}
        guiGraphics.fill( left, top, right, bottom, HUD_BACKGROUND);
        guiGraphics.fill( left, top, right, top + 1, HUD_BORDER);
        guiGraphics.fill( left, bottom - 1, right, bottom, HUD_BORDER);
        guiGraphics.fill( left, top, left + 1, bottom, HUD_BORDER);
        guiGraphics.fill( right - 1, top, right, bottom, HUD_BORDER);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        guiGraphics.fill( left, top, right, bottom, HUD_BACKGROUND);
        guiGraphics.fill( left, top, right, top + 1, HUD_BORDER);
        guiGraphics.fill( left, bottom - 1, right, bottom, HUD_BORDER);
        guiGraphics.fill( left, top, left + 1, bottom, HUD_BORDER);
        guiGraphics.fill( right - 1, top, right, bottom, HUD_BORDER);
{% endcase %}

{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        SFMFontUtils.draw(guiGraphics, this.font, this.title, left + 8, top + 7, HUD_TEXT, true);
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        SFMFontUtils.draw(poseStack, this.font, this.title, left + 8, top + 7, HUD_TEXT, true);
{% else %}
        SFMFontUtils.draw(guiGraphics, this.font, this.title, left + 8, top + 7, HUD_TEXT, true);
{% endif %}
{% endcase %}
        SFMFontUtils.draw(
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
                guiGraphics,
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
                poseStack,
{% else %}
                guiGraphics,
{% endif %}
{% endcase %}
                this.font,
                String.format(
                        "cursor %.1f, %.1f  zoom %.2fx",
                        model().cursorCanvasX(),
                        model().cursorCanvasY(),
                        zoom
                ),
                left + 8,
                top + 22,
                HUD_MUTED,
                true
        );
    }

{% case minecraft_version %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
    private void renderInputDiagnostics(GuiGraphicsExtractor guiGraphics) {
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
    private void renderInputDiagnostics(GuiGraphics guiGraphics) {
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if targets.mc_1_21_1 %}
    private void renderInputDiagnostics(GuiGraphics poseStack) {
{% else %}
    private void renderInputDiagnostics(PoseStack poseStack) {
{% endif %}
{% else %}
    private void renderInputDiagnostics(GuiGraphics guiGraphics) {
{% endif %}
{% endcase %}
        if (inputEvents.isEmpty()) {
            return;
        }
        int left = 8;
        int lineHeight = this.font.lineHeight + 2;
        int height = inputEvents.size() * lineHeight + 12;
        int top = Math.max(112, this.height - height - 8);
        int right = Math.min(this.width - 8, 420);
        int bottom = top + height;
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        fill(poseStack, left, top, right, bottom, HUD_BACKGROUND);
        fill(poseStack, left, top, right, top + 1, HUD_BORDER);
        fill(poseStack, left, bottom - 1, right, bottom, HUD_BORDER);
        fill(poseStack, left, top, left + 1, bottom, HUD_BORDER);
        fill(poseStack, right - 1, top, right, bottom, HUD_BORDER);
{% else %}
        guiGraphics.fill( left, top, right, bottom, HUD_BACKGROUND);
        guiGraphics.fill( left, top, right, top + 1, HUD_BORDER);
        guiGraphics.fill( left, bottom - 1, right, bottom, HUD_BORDER);
        guiGraphics.fill( left, top, left + 1, bottom, HUD_BORDER);
        guiGraphics.fill( right - 1, top, right, bottom, HUD_BORDER);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        guiGraphics.fill( left, top, right, bottom, HUD_BACKGROUND);
        guiGraphics.fill( left, top, right, top + 1, HUD_BORDER);
        guiGraphics.fill( left, bottom - 1, right, bottom, HUD_BORDER);
        guiGraphics.fill( left, top, left + 1, bottom, HUD_BORDER);
        guiGraphics.fill( right - 1, top, right, bottom, HUD_BORDER);
{% endcase %}
        int y = top + 6;
        for (String event : inputEvents) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            SFMFontUtils.draw(guiGraphics, this.font, event, left + 6, y, HUD_MUTED, true);
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            SFMFontUtils.draw(poseStack, this.font, event, left + 6, y, HUD_MUTED, true);
{% else %}
            SFMFontUtils.draw(guiGraphics, this.font, event, left + 6, y, HUD_MUTED, true);
{% endif %}
{% endcase %}
            y += lineHeight;
        }
    }

    private String modifierText(int modifiers) {
        List<String> parts = new ArrayList<>();
        if ((modifiers & GLFW.GLFW_MOD_CONTROL) != 0) {
            parts.add("ctrl");
        }
        if ((modifiers & GLFW.GLFW_MOD_SHIFT) != 0) {
            parts.add("shift");
        }
        if ((modifiers & GLFW.GLFW_MOD_ALT) != 0) {
            parts.add("alt");
        }
        if ((modifiers & GLFW.GLFW_MOD_SUPER) != 0) {
            parts.add("super");
        }
        return parts.isEmpty() ? "none" : String.join("+", parts);
    }

    private double canvasToScreenX(double canvasX) {
        return (canvasX - cameraX) * zoom + this.width / 2.0D;
    }

    private double canvasToScreenY(double canvasY) {
        return (canvasY - cameraY) * zoom + this.height / 2.0D;
    }

    private double screenToCanvasX(double screenX) {
        return (screenX - this.width / 2.0D) / zoom + cameraX;
    }

    private double screenToCanvasY(double screenY) {
        return (screenY - this.height / 2.0D) / zoom + cameraY;
    }

{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% else %}
    private MutableComponent sfmlButtonTooltip() {
        return DRAW_CANVAS_SFML_BUTTON_TOOLTIP_PREFIX.getComponent()
                .append(Component.literal("SFML.g4").withStyle(ChatFormatting.AQUA));
    }

{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
    private MutableComponent sfmlButtonTooltip() {
        return DRAW_CANVAS_SFML_BUTTON_TOOLTIP_PREFIX.getComponent()
                .append(Component.literal("SFML.g4").withStyle(ChatFormatting.AQUA));
    }

{% endcase %}
    private MutableComponent doneButtonTooltip() {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        return DRAW_CANVAS_DONE_BUTTON_TOOLTIP_PREFIX.getComponent()
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        return TEXT_EDITOR_V3_DONE_BUTTON_TOOLTIP_PREFIX.getComponent()
{% else %}
        return DRAW_CANVAS_DONE_BUTTON_TOOLTIP_PREFIX.getComponent()
{% endif %}
{% endcase %}
                .append(Component.literal("Shift+Enter").withStyle(ChatFormatting.AQUA))
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
                .append(DRAW_CANVAS_DONE_BUTTON_TOOLTIP_SUFFIX.getComponent());
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
                .append(TEXT_EDITOR_V3_DONE_BUTTON_TOOLTIP_SUFFIX.getComponent());
{% else %}
                .append(DRAW_CANVAS_DONE_BUTTON_TOOLTIP_SUFFIX.getComponent());
{% endif %}
{% endcase %}
    }

    private void beginGrammarInsertDrag(
            double mouseX,
            double mouseY
    ) {
        draggingGrammarInsert = true;
        grammarInsertStartX = mouseX;
        grammarInsertStartY = mouseY;
        loadGrammarContent();
        focusMainCanvas();
    }

    private void finishGrammarInsertDrag(
            double mouseX,
            double mouseY
    ) {
        draggingGrammarInsert = false;
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% else %}
        if (sfmlButton != null && sfmlButton.isMouseOver(mouseX, mouseY)) {
            return;
        }
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        if (sfmlButton != null && sfmlButton.isMouseOver(mouseX, mouseY)) {
            return;
        }
{% endcase %}
        double canvasX = screenToCanvasX(mouseX);
        double canvasY = screenToCanvasY(mouseY);
        EmbeddedDocument document = EmbeddedDocument.create(
                "SFML.g4",
                copyModel(grammarModel),
                canvasX,
                canvasY,
                Math.max(260.0D, 360.0D / zoom),
                Math.max(160.0D, 220.0D / zoom),
                this.font.lineHeight
        );
        embeddedDocuments.add(document);
        focusMainCanvas();
    }

    private SFMDrawCanvasModel copyModel(SFMDrawCanvasModel source) {
        SFMDrawCanvasModel copy = new SFMDrawCanvasModel();
        for (SFMDrawCanvasModel.CanvasGlyph glyph : source.glyphs()) {
            copy.glyphs().add(new SFMDrawCanvasModel.CanvasGlyph(glyph.text(), glyph.x(), glyph.y(), glyph.width()));
        }
        copy.moveCursorToDocumentStart();
        return copy;
    }

    private boolean beginEmbeddedDocumentResize(
            double mouseX,
            double mouseY
    ) {
        for (int i = embeddedDocuments.size() - 1; i >= 0; i--) {
            EmbeddedDocument document = embeddedDocuments.get(i);
            ResizeCorner corner = embeddedDocumentResizeCornerAt(document, mouseX, mouseY);
            if (corner == null) {
                continue;
            }
            resizingEmbeddedDocument = document;
            resizingCorner = corner;
            switch (corner) {
                case TOP_LEFT -> {
                    resizeAnchorX = document.canvasX + document.canvasWidth;
                    resizeAnchorY = document.canvasY + document.canvasHeight;
                }
                case TOP_RIGHT -> {
                    resizeAnchorX = document.canvasX;
                    resizeAnchorY = document.canvasY + document.canvasHeight;
                }
                case BOTTOM_LEFT -> {
                    resizeAnchorX = document.canvasX + document.canvasWidth;
                    resizeAnchorY = document.canvasY;
                }
                case BOTTOM_RIGHT -> {
                    resizeAnchorX = document.canvasX;
                    resizeAnchorY = document.canvasY;
                }
            }
            return true;
        }
        return false;
    }

    private void resizeEmbeddedDocument(
            double mouseX,
            double mouseY
    ) {
        if (resizingEmbeddedDocument == null || resizingCorner == null) {
            return;
        }
        double canvasX = screenToCanvasX(mouseX);
        double canvasY = screenToCanvasY(mouseY);
        resizingEmbeddedDocument.resizeFromCorner(resizingCorner, resizeAnchorX, resizeAnchorY, canvasX, canvasY);
        resizingEmbeddedDocument.fitContent(this.font.lineHeight);
    }

    private ResizeCorner embeddedDocumentResizeCornerAt(
            EmbeddedDocument document,
            double mouseX,
            double mouseY
    ) {
        double left = canvasToScreenX(document.canvasX);
        double top = canvasToScreenY(document.canvasY);
        double right = canvasToScreenX(document.canvasX + document.canvasWidth);
        double bottom = canvasToScreenY(document.canvasY + document.canvasHeight);
        if (isNear(mouseX, mouseY, left, top)) {
            return ResizeCorner.TOP_LEFT;
        }
        if (isNear(mouseX, mouseY, right, top)) {
            return ResizeCorner.TOP_RIGHT;
        }
        if (isNear(mouseX, mouseY, left, bottom)) {
            return ResizeCorner.BOTTOM_LEFT;
        }
        if (isNear(mouseX, mouseY, right, bottom)) {
            return ResizeCorner.BOTTOM_RIGHT;
        }
        return null;
    }

    private boolean isNear(
            double mouseX,
            double mouseY,
            double targetX,
            double targetY
    ) {
        return Math.abs(mouseX - targetX) <= 8.0D && Math.abs(mouseY - targetY) <= 8.0D;
    }

    private void toggleGrammarPanel() {
        grammarPanelVisible = !grammarPanelVisible;
        if (grammarFocusTarget != null) {
            grammarFocusTarget.visible = grammarPanelVisible;
            grammarFocusTarget.active = grammarPanelVisible;
        }
        if (grammarPanelVisible) {
            loadGrammarContent();
            initializeGrammarCamera();
            focusGrammarPanel();
        } else {
            focusMainCanvas();
        }
    }

    private void loadGrammarContent() {
        if (grammarContentLoaded) {
            return;
        }
        grammarContentLoaded = true;
        grammarModel = new SFMDrawCanvasModel();
        grammarModel.typeText(readGrammarResource(), this.font::width, this.font.lineHeight);
        grammarModel.moveCursorToDocumentStart();
    }

{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
{% endcase %}
    private String readGrammarResource() {
{% case minecraft_version %}
{% when "26.1.2" %}
        Map<Identifier, Resource> resources = Minecraft.getInstance()
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
        Map<ResourceLocation, Resource> resources = Minecraft.getInstance()
{% endcase %}
                .getResourceManager()
                .listResources("grammar/sfml", location -> location.equals(SFML_GRAMMAR_RESOURCE));
        Resource resource = resources.get(SFML_GRAMMAR_RESOURCE);
        if (resource == null) {
            return "// Missing runtime grammar resource: " + SFML_GRAMMAR_RESOURCE;
        }
        try (BufferedReader reader = resource.openAsReader()) {
            return reader.lines().collect(Collectors.joining("\n"));
        } catch (IOException e) {
            return "// Failed to read runtime grammar resource: " + SFML_GRAMMAR_RESOURCE + "\n// " + e.getMessage();
        }
    }

    private void initializeGrammarCamera() {
        if (grammarCameraInitialized) {
            return;
        }
        grammarCameraX = (grammarPanelWidth() / 2.0D - DEFAULT_ORIGIN_MARGIN) / grammarZoom;
        grammarCameraY = (grammarPanelHeight() / 2.0D - DEFAULT_ORIGIN_MARGIN) / grammarZoom;
        grammarCameraInitialized = true;
    }

    private void focusMainCanvas() {
        this.setFocused(canvasFocusTarget);
        if (canvasFocusTarget != null) {
            canvasFocusTarget.setFocused(true);
        }
        if (grammarFocusTarget != null) {
            grammarFocusTarget.setFocused(false);
        }
    }

    private void focusGrammarPanel() {
        if (grammarFocusTarget == null) {
            return;
        }
        this.setFocused(grammarFocusTarget);
        grammarFocusTarget.setFocused(true);
        if (canvasFocusTarget != null) {
            canvasFocusTarget.setFocused(false);
        }
    }

    private boolean isGrammarPanelFocused() {
        return grammarPanelVisible && grammarFocusTarget != null && grammarFocusTarget.isFocused();
    }

    private int grammarPanelWidth() {
        return Math.max(220, Math.min(this.width - 32, 540));
    }

    private int grammarPanelHeight() {
        return Math.max(120, this.height - 84);
    }

    private int grammarPanelLeft() {
        return this.width - grammarPanelWidth() - 16;
    }

    private int grammarPanelTop() {
        return 28;
    }

    private double grammarPanelCenterX() {
        return grammarPanelLeft() + grammarPanelWidth() / 2.0D;
    }

    private double grammarPanelCenterY() {
        return grammarPanelTop() + grammarPanelHeight() / 2.0D;
    }

    private boolean isInGrammarPanel(
            double mouseX,
            double mouseY
    ) {
        return mouseX >= grammarPanelLeft()
               && mouseX < grammarPanelLeft() + grammarPanelWidth()
               && mouseY >= grammarPanelTop()
               && mouseY < grammarPanelTop() + grammarPanelHeight();
    }

    private void beginGrammarPan(
            double mouseX,
            double mouseY
    ) {
        grammarPanning = true;
        grammarPanAnchorMouseX = mouseX;
        grammarPanAnchorMouseY = mouseY;
        grammarPanAnchorCameraX = grammarCameraX;
        grammarPanAnchorCameraY = grammarCameraY;
    }

    private void grammarPanCamera(
            double screenDeltaX,
            double screenDeltaY
    ) {
        grammarCameraX += screenDeltaX / grammarZoom;
        grammarCameraY += screenDeltaY / grammarZoom;
    }

    private void grammarZoomAtPanelCenter(double scaleFactor) {
        double focusX = grammarScreenToCanvasX(grammarPanelCenterX());
        double focusY = grammarScreenToCanvasY(grammarPanelCenterY());
        grammarZoom = Mth.clamp(grammarZoom * scaleFactor, MIN_ZOOM, MAX_ZOOM);
        grammarCameraX = focusX;
        grammarCameraY = focusY;
    }

    private void fitGrammarContentToPanel() {
        if (grammarModel.glyphs().isEmpty()) {
            grammarZoom = 1.0D;
            initializeGrammarCamera();
            return;
        }

        double left = Double.POSITIVE_INFINITY;
        double top = Double.POSITIVE_INFINITY;
        double right = Double.NEGATIVE_INFINITY;
        double bottom = Double.NEGATIVE_INFINITY;
        for (SFMDrawCanvasModel.CanvasGlyph glyph : grammarModel.glyphs()) {
            left = Math.min(left, glyph.x());
            top = Math.min(top, glyph.y());
            right = Math.max(right, glyph.x() + glyph.width());
            bottom = Math.max(bottom, glyph.y() + this.font.lineHeight);
        }

        double contentWidth = Math.max(1.0D, right - left);
        double contentHeight = Math.max(1.0D, bottom - top);
        double availableWidth = Math.max(1.0D, grammarPanelWidth() - FIT_CONTENT_MARGIN * 2.0D);
        double availableHeight = Math.max(1.0D, grammarPanelHeight() - FIT_CONTENT_MARGIN * 2.0D);
        grammarZoom = Mth.clamp(Math.min(availableWidth / contentWidth, availableHeight / contentHeight), MIN_ZOOM, MAX_ZOOM);
        grammarCameraX = (left + right) / 2.0D;
        grammarCameraY = (top + bottom) / 2.0D;
    }

    private double grammarCanvasToScreenX(double canvasX) {
        return (canvasX - grammarCameraX) * grammarZoom + grammarPanelCenterX();
    }

    private double grammarCanvasToScreenY(double canvasY) {
        return (canvasY - grammarCameraY) * grammarZoom + grammarPanelCenterY();
    }

    private double grammarScreenToCanvasX(double screenX) {
        return (screenX - grammarPanelCenterX()) / grammarZoom + grammarCameraX;
    }

    private double grammarScreenToCanvasY(double screenY) {
        return (screenY - grammarPanelCenterY()) / grammarZoom + grammarCameraY;
    }

{% case minecraft_version %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
    private void renderGrammarPanel(GuiGraphicsExtractor guiGraphics) {
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
    private void renderGrammarPanel(GuiGraphics guiGraphics) {
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if targets.mc_1_21_1 %}
    private void renderGrammarPanel(GuiGraphics poseStack) {
{% else %}
    private void renderGrammarPanel(PoseStack poseStack) {
{% endif %}
{% else %}
    private void renderGrammarPanel(GuiGraphics guiGraphics) {
{% endif %}
{% endcase %}
        loadGrammarContent();
        initializeGrammarCamera();
        int left = grammarPanelLeft();
        int top = grammarPanelTop();
        int right = left + grammarPanelWidth();
        int bottom = top + grammarPanelHeight();
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        fill(poseStack, left, top, right, bottom, PANEL_BACKGROUND);
{% else %}
        guiGraphics.fill( left, top, right, bottom, PANEL_BACKGROUND);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        guiGraphics.fill( left, top, right, bottom, PANEL_BACKGROUND);
{% endcase %}

        int tabWidth = 70;
        int tabHeight = 16;
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        fill(poseStack, left + 8, top - tabHeight, left + 8 + tabWidth, top, PANEL_TAB_BACKGROUND);
        drawRectOutline(poseStack, left + 8, top - tabHeight, left + 8 + tabWidth, top + 1, HUD_BORDER);
        SFMFontUtils.draw(poseStack, this.font, Component.literal("SFML.g4"), left + 14, top - tabHeight + 4, HUD_TEXT, true);
{% else %}
        guiGraphics.fill( left + 8, top - tabHeight, left + 8 + tabWidth, top, PANEL_TAB_BACKGROUND);
        drawRectOutline(guiGraphics, left + 8, top - tabHeight, left + 8 + tabWidth, top + 1, HUD_BORDER);
        SFMFontUtils.draw(guiGraphics, this.font, Component.literal("SFML.g4"), left + 14, top - tabHeight + 4, HUD_TEXT, true);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        guiGraphics.fill( left + 8, top - tabHeight, left + 8 + tabWidth, top, PANEL_TAB_BACKGROUND);
        drawRectOutline(guiGraphics, left + 8, top - tabHeight, left + 8 + tabWidth, top + 1, HUD_BORDER);
        SFMFontUtils.draw(guiGraphics, this.font, Component.literal("SFML.g4"), left + 14, top - tabHeight + 4, HUD_TEXT, true);
{% endcase %}

{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        renderGrammarGlyphs(guiGraphics);
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        renderGrammarGlyphs(poseStack);
{% else %}
        renderGrammarGlyphs(guiGraphics);
{% endif %}
{% endcase %}
        if (!hideSelection) {
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            renderGrammarGlyphSelectionHighlights(guiGraphics);
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            renderGrammarGlyphSelectionHighlights(poseStack);
{% else %}
            renderGrammarGlyphSelectionHighlights(guiGraphics);
{% endif %}
{% endcase %}
        }
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        renderGrammarCanvasCursor(guiGraphics);
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        renderGrammarCanvasCursor(poseStack);
{% else %}
        renderGrammarCanvasCursor(guiGraphics);
{% endif %}
{% endcase %}

{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
        drawRectOutline(guiGraphics, left, top, right, bottom, isGrammarPanelFocused() ? FOCUS_BORDER : HUD_BORDER);
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
        drawRectOutline(poseStack, left, top, right, bottom, isGrammarPanelFocused() ? FOCUS_BORDER : HUD_BORDER);
{% else %}
        drawRectOutline(guiGraphics, left, top, right, bottom, isGrammarPanelFocused() ? FOCUS_BORDER : HUD_BORDER);
{% endif %}
{% endcase %}
    }

{% case minecraft_version %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
    private void renderGrammarGlyphs(GuiGraphicsExtractor guiGraphics) {
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
    private void renderGrammarGlyphs(GuiGraphics guiGraphics) {
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if targets.mc_1_21_1 %}
    private void renderGrammarGlyphs(GuiGraphics poseStack) {
{% else %}
    private void renderGrammarGlyphs(PoseStack poseStack) {
{% endif %}
{% else %}
    private void renderGrammarGlyphs(GuiGraphics guiGraphics) {
{% endif %}
{% endcase %}
        Map<SFMDrawCanvasModel.CanvasGlyph, Integer> glyphColours = SFMDrawCanvasSyntaxHighlightingHelper.buildAntlrGrammarHighlightColours(
                grammarModel.glyphs(),
                this.font.width(" "),
                this.font.lineHeight,
                GLYPH
        );
        int left = grammarPanelLeft();
        int top = grammarPanelTop();
        int right = left + grammarPanelWidth();
        int bottom = top + grammarPanelHeight();
        for (SFMDrawCanvasModel.CanvasGlyph glyph : grammarModel.glyphs()) {
            double screenX = grammarCanvasToScreenX(glyph.x());
            double screenY = grammarCanvasToScreenY(glyph.y());
            if (screenX > right || screenX + glyph.width() * grammarZoom < left || screenY > bottom || screenY + this.font.lineHeight * grammarZoom < top) {
                continue;
            }
{% case minecraft_version %}
{% when "26.1.2" %}
            guiGraphics.pose().pushMatrix();
            guiGraphics.pose().translate((float) screenX, (float) screenY);
            guiGraphics.pose().scale((float) grammarZoom, (float) grammarZoom);
            SFMFontUtils.draw(guiGraphics, this.font, glyph.text(), 0, 0, glyphColours.getOrDefault(glyph, GLYPH), true);
            guiGraphics.pose().popMatrix();
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
            guiGraphics.pose().pushPose();
            guiGraphics.pose().translate(screenX, screenY, 0.0D);
            guiGraphics.pose().scale((float) grammarZoom, (float) grammarZoom, 1.0F);
            SFMFontUtils.draw(guiGraphics, this.font, glyph.text(), 0, 0, glyphColours.getOrDefault(glyph, GLYPH), true);
            guiGraphics.pose().popPose();
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if targets.mc_1_21_1 %}
            poseStack.pose().pushPose();
{% else %}
            poseStack.pushPose();
{% endif %}
{% if targets.mc_1_21_1 %}
            poseStack.pose().translate(screenX, screenY, 0.0D);
{% else %}
            poseStack.translate(screenX, screenY, 0.0D);
{% endif %}
{% if targets.mc_1_21_1 %}
            poseStack.pose().scale((float) grammarZoom, (float) grammarZoom, 1.0F);
{% else %}
            poseStack.scale((float) grammarZoom, (float) grammarZoom, 1.0F);
{% endif %}
            SFMFontUtils.draw(poseStack, this.font, glyph.text(), 0, 0, glyphColours.getOrDefault(glyph, GLYPH), true);
{% if targets.mc_1_21_1 %}
            poseStack.pose().popPose();
{% else %}
            poseStack.popPose();
{% endif %}
{% else %}
            guiGraphics.pose().pushPose();
            guiGraphics.pose().translate(screenX, screenY, 0.0D);
            guiGraphics.pose().scale((float) grammarZoom, (float) grammarZoom, 1.0F);
            SFMFontUtils.draw(guiGraphics, this.font, glyph.text(), 0, 0, glyphColours.getOrDefault(glyph, GLYPH), true);
            guiGraphics.pose().popPose();
{% endif %}
{% endcase %}
        }
    }

{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
    @MCVersionDependentBehaviour
    private void renderGrammarGlyphSelectionHighlights(GuiGraphics guiGraphics) {
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
    private void renderGrammarGlyphSelectionHighlights(GuiGraphicsExtractor guiGraphics) {
{% when "1.19.4" %}
    @MCVersionDependentBehaviour
{% if targets.mc_1_21_1 %}
    private void renderGrammarGlyphSelectionHighlights(GuiGraphics poseStack) {
{% else %}
    private void renderGrammarGlyphSelectionHighlights(PoseStack poseStack) {
{% endif %}
{% when "1.19.2", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if targets.mc_1_21_1 %}
    private void renderGrammarGlyphSelectionHighlights(GuiGraphics poseStack) {
{% else %}
    private void renderGrammarGlyphSelectionHighlights(PoseStack poseStack) {
{% endif %}
{% else %}
    @MCVersionDependentBehaviour
    private void renderGrammarGlyphSelectionHighlights(GuiGraphics guiGraphics) {
{% endif %}
{% endcase %}
        List<CanvasRect> mask = new ArrayList<>();
        int left = grammarPanelLeft();
        int top = grammarPanelTop();
        int right = left + grammarPanelWidth();
        int bottom = top + grammarPanelHeight();
        for (SFMDrawCanvasModel.CanvasGlyph glyph : grammarModel.glyphs()) {
            if (uniqueCursorInGlyphBounds(grammarModel, glyph) == null) {
                continue;
            }
            mask.add(new CanvasRect(
                    Mth.clamp(grammarCanvasToScreenX(glyph.x()), left, right),
                    Mth.clamp(grammarCanvasToScreenY(glyph.y()), top, bottom),
                    Mth.clamp(grammarCanvasToScreenX(glyph.x() + glyph.width()), left, right),
                    Mth.clamp(grammarCanvasToScreenY(glyph.y() + this.font.lineHeight), top, bottom)
            ));
        }
        for (CanvasRect rect : unionRects(mask)) {
            SFMScreenRenderUtils.renderHighlight(
{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
                    guiGraphics,
                    Mth.floor(rect.left()),
                    Mth.floor(rect.top()),
                    Mth.ceil(Math.max(rect.left() + 1.0D, rect.right())),
                    Mth.ceil(Math.max(rect.top() + 1.0D, rect.bottom()))
{% when "1.19.4" %}
                    poseStack,
                    Mth.floor(rect.left()),
                    Mth.floor(rect.top()),
                    Mth.ceil(Math.max(rect.left() + 1.0D, rect.right())),
                    Mth.ceil(Math.max(rect.top() + 1.0D, rect.bottom()))
{% when "1.19.2", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
                    poseStack,
                    rect.left(),
                    rect.top(),
                    Math.max(rect.left() + 1.0D, rect.right()),
                    Math.max(rect.top() + 1.0D, rect.bottom())
{% else %}
                    guiGraphics,
                    Mth.floor(rect.left()),
                    Mth.floor(rect.top()),
                    Mth.ceil(Math.max(rect.left() + 1.0D, rect.right())),
                    Mth.ceil(Math.max(rect.top() + 1.0D, rect.bottom()))
{% endif %}
{% endcase %}
            );
        }
    }

{% case minecraft_version %}
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
    private void renderGrammarCanvasCursor(GuiGraphicsExtractor guiGraphics) {
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
    private void renderGrammarCanvasCursor(GuiGraphics guiGraphics) {
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if targets.mc_1_21_1 %}
    private void renderGrammarCanvasCursor(GuiGraphics poseStack) {
{% else %}
    private void renderGrammarCanvasCursor(PoseStack poseStack) {
{% endif %}
{% else %}
    private void renderGrammarCanvasCursor(GuiGraphics guiGraphics) {
{% endif %}
{% endcase %}
        for (int i = 0; i < grammarModel.cursors().size(); i++) {
            SFMDrawCanvasModel.CanvasCursor cursor = grammarModel.cursors().get(i);
            if (!hideSelection && isUniqueCursorInAnyGlyphBounds(grammarModel, cursor)) {
                continue;
            }
            int screenX = (int) Math.round(grammarCanvasToScreenX(cursor.x()));
            int screenY = (int) Math.round(grammarCanvasToScreenY(cursor.y()));
            if (!isInGrammarPanel(screenX, screenY)) {
                continue;
            }
            int size = grammarPanning ? 8 : 6;
            int cursorSize = cursor.active() ? size + 2 : size;
            if (i == grammarModel.focusedCursorIndex()) {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
                SFMGuiCrosshair.draw(poseStack, screenX, screenY, cursorSize + 2, focusedCursorOutlineColor(cursor.color()));
{% else %}
                drawCrosshair(guiGraphics, screenX, screenY, cursorSize + 2, focusedCursorOutlineColor(cursor.color()));
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
                drawCrosshair(guiGraphics, screenX, screenY, cursorSize + 2, focusedCursorOutlineColor(cursor.color()));
{% endcase %}
            }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
            SFMGuiCrosshair.draw(poseStack, screenX, screenY, cursorSize, cursor.active() ? cursor.color() : inactiveCursorColor(cursor.color()));
{% else %}
            drawCrosshair(guiGraphics, screenX, screenY, cursorSize, cursor.active() ? cursor.color() : inactiveCursorColor(cursor.color()));
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
            drawCrosshair(guiGraphics, screenX, screenY, cursorSize, cursor.active() ? cursor.color() : inactiveCursorColor(cursor.color()));
{% endcase %}
        }
    }

{% case minecraft_version %}
{% when "1.19.4" %}
    @MCVersionDependentBehaviour
    private static int buttonRight(Button button) {
        return button.getX() + button.getWidth();
    }

{% if targets.mc_1_21_1 %}
    private void renderReadOnlyChrome(GuiGraphics poseStack) {
{% else %}
    private void renderReadOnlyChrome(PoseStack poseStack) {
{% endif %}
        if (openContext == null || !openContext.readOnly() || configButtonBounds == null || doneButtonBounds == null) {
            return;
        }
        Component message = TEXT_EDITOR_V3_READ_ONLY_DOCUMENT.getComponent();
        // Reserve the entire left toolbar group, not only the original # button.
        SFMTextEditorReadOnlyChrome.Rect leftControls = pointerButton == null
                ? configButtonBounds
                : new SFMTextEditorReadOnlyChrome.Rect(
                        configButtonBounds.x(), configButtonBounds.y(),
                        Math.max(configButtonBounds.width(), buttonRight(pointerButton) - configButtonBounds.x()),
                        configButtonBounds.height());
        SFMTextEditorReadOnlyChrome.layout(
                true,
                leftControls,
                doneButtonBounds,
                this.font.width(message),
                this.font.lineHeight
        ).ifPresent(layout -> {
            SFMTextEditorReadOnlyChrome.Rect background = layout.background();
            fill(
                    poseStack,
                    background.x(),
                    background.y(),
                    background.right(),
                    background.bottom(),
                    READ_ONLY_CHROME_BACKGROUND
            );
            if (background.width() >= 3 && background.height() >= 3) {
                drawRectOutline(
                        poseStack,
                        background.x(),
                        background.y(),
                        background.right(),
                        background.bottom(),
                        HUD_BORDER
                );
            }

            SFMTextEditorReadOnlyChrome.Rect textArea = layout.textArea();
            String rendered = this.font.plainSubstrByWidth(message.getString(), textArea.width());
            if (rendered.isEmpty()) return;
            int textX = textArea.x() + (textArea.width() - this.font.width(rendered)) / 2;
            SFMFontUtils.draw(poseStack, this.font, rendered, textX, textArea.y(), HUD_TEXT, true);
        });
{% when "26.1.2" %}
    @MCVersionDependentBehaviour
    private void renderReadOnlyMessage(GuiGraphicsExtractor guiGraphics) {
        Component message = DRAW_CANVAS_READ_ONLY_DOCUMENT.getComponent();
        int width = this.font.width(message);
        int left = (this.width - width) / 2 - 8;
        int top = this.height - 48;
        int right = left + width + 16;
        int bottom = top + this.font.lineHeight + 10;
        guiGraphics.fill( left, top, right, bottom, HUD_BACKGROUND);
        drawRectOutline(guiGraphics, left, top, right, bottom, HUD_BORDER);
        SFMFontUtils.draw(guiGraphics, this.font, message, left + 8, top + 5, HUD_TEXT, true);
{% when "1.19.2", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if targets.mc_1_21_1 %}
    private void renderReadOnlyChrome(GuiGraphics poseStack) {
{% else %}
    private void renderReadOnlyChrome(PoseStack poseStack) {
{% endif %}
        if (openContext == null || !openContext.readOnly() || configButtonBounds == null || doneButtonBounds == null) {
            return;
        }
        Component message = TEXT_EDITOR_V3_READ_ONLY_DOCUMENT.getComponent();
        // Reserve the entire left toolbar group, not only the original # button.
        SFMTextEditorReadOnlyChrome.Rect leftControls = pointerButton == null
                ? configButtonBounds
                : new SFMTextEditorReadOnlyChrome.Rect(
                        configButtonBounds.x(), configButtonBounds.y(),
{% if targets.mc_1_21_1 %}
                        Math.max(configButtonBounds.width(), pointerButton.getX() + pointerButton.getWidth() - configButtonBounds.x()),
{% else %}
                        Math.max(configButtonBounds.width(), pointerButton.x + pointerButton.getWidth() - configButtonBounds.x()),
{% endif %}
                        configButtonBounds.height());
        SFMTextEditorReadOnlyChrome.layout(
                true,
                leftControls,
                doneButtonBounds,
                this.font.width(message),
                this.font.lineHeight
        ).ifPresent(layout -> {
            SFMTextEditorReadOnlyChrome.Rect background = layout.background();
            fill(
                    poseStack,
                    background.x(),
                    background.y(),
                    background.right(),
                    background.bottom(),
                    READ_ONLY_CHROME_BACKGROUND
            );
            if (background.width() >= 3 && background.height() >= 3) {
                drawRectOutline(
                        poseStack,
                        background.x(),
                        background.y(),
                        background.right(),
                        background.bottom(),
                        HUD_BORDER
                );
            }

            SFMTextEditorReadOnlyChrome.Rect textArea = layout.textArea();
            String rendered = this.font.plainSubstrByWidth(message.getString(), textArea.width());
            if (rendered.isEmpty()) return;
            int textX = textArea.x() + (textArea.width() - this.font.width(rendered)) / 2;
            SFMFontUtils.draw(poseStack, this.font, rendered, textX, textArea.y(), HUD_TEXT, true);
        });
{% else %}
    private void renderReadOnlyMessage(GuiGraphics guiGraphics) {
        Component message = DRAW_CANVAS_READ_ONLY_DOCUMENT.getComponent();
        int width = this.font.width(message);
        int left = (this.width - width) / 2 - 8;
        int top = this.height - 48;
        int right = left + width + 16;
        int bottom = top + this.font.lineHeight + 10;
        guiGraphics.fill( left, top, right, bottom, HUD_BACKGROUND);
        drawRectOutline(guiGraphics, left, top, right, bottom, HUD_BORDER);
        SFMFontUtils.draw(guiGraphics, this.font, message, left + 8, top + 5, HUD_TEXT, true);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21" %}
    private void renderReadOnlyMessage(GuiGraphics guiGraphics) {
        Component message = DRAW_CANVAS_READ_ONLY_DOCUMENT.getComponent();
        int width = this.font.width(message);
        int left = (this.width - width) / 2 - 8;
        int top = this.height - 48;
        int right = left + width + 16;
        int bottom = top + this.font.lineHeight + 10;
        guiGraphics.fill( left, top, right, bottom, HUD_BACKGROUND);
        drawRectOutline(guiGraphics, left, top, right, bottom, HUD_BORDER);
        SFMFontUtils.draw(guiGraphics, this.font, message, left + 8, top + 5, HUD_TEXT, true);
{% endcase %}
    }

    private void copyGrammarTextToClipboard() {
        try {
            Minecraft.getInstance().keyboardHandler.setClipboard(grammarModel.copyableText(this.font.width(" "), this.font.lineHeight));
        } catch (Throwable ignored) {
        }
    }

    private record CanvasPoint(
            double x,
            double y
    ) {
    }

    private static class EmbeddedDocument {
        private static final double MIN_WIDTH = 120.0D;
        private static final double MIN_HEIGHT = 80.0D;
        private final String title;
        private final SFMDrawCanvasModel model;
        private double canvasX;
        private double canvasY;
        private double canvasWidth;
        private double canvasHeight;
        private double cameraX;
        private double cameraY;
        private double contentZoom = 1.0D;

        private EmbeddedDocument(
                String title,
                SFMDrawCanvasModel model,
                double canvasX,
                double canvasY,
                double canvasWidth,
                double canvasHeight
        ) {
            this.title = title;
            this.model = model;
            this.canvasX = canvasX;
            this.canvasY = canvasY;
            this.canvasWidth = canvasWidth;
            this.canvasHeight = canvasHeight;
        }

        private static EmbeddedDocument create(
                String title,
                SFMDrawCanvasModel model,
                double canvasX,
                double canvasY,
                double canvasWidth,
                double canvasHeight,
                int lineHeight
        ) {
            EmbeddedDocument document = new EmbeddedDocument(title, model, canvasX, canvasY, canvasWidth, canvasHeight);
            document.fitContent(lineHeight);
            return document;
        }

        private void resizeFromCorner(
                ResizeCorner corner,
                double anchorX,
                double anchorY,
                double movingX,
                double movingY
        ) {
            double left = Math.min(anchorX, movingX);
            double right = Math.max(anchorX, movingX);
            double top = Math.min(anchorY, movingY);
            double bottom = Math.max(anchorY, movingY);
            if (right - left < MIN_WIDTH) {
                if (corner == ResizeCorner.TOP_LEFT || corner == ResizeCorner.BOTTOM_LEFT) {
                    left = right - MIN_WIDTH;
                } else {
                    right = left + MIN_WIDTH;
                }
            }
            if (bottom - top < MIN_HEIGHT) {
                if (corner == ResizeCorner.TOP_LEFT || corner == ResizeCorner.TOP_RIGHT) {
                    top = bottom - MIN_HEIGHT;
                } else {
                    bottom = top + MIN_HEIGHT;
                }
            }
            canvasX = left;
            canvasY = top;
            canvasWidth = right - left;
            canvasHeight = bottom - top;
        }

        private void fitContent(int lineHeight) {
            if (model.glyphs().isEmpty()) {
                cameraX = 0.0D;
                cameraY = 0.0D;
                contentZoom = 1.0D;
                return;
            }
            double left = Double.POSITIVE_INFINITY;
            double top = Double.POSITIVE_INFINITY;
            double right = Double.NEGATIVE_INFINITY;
            double bottom = Double.NEGATIVE_INFINITY;
            for (SFMDrawCanvasModel.CanvasGlyph glyph : model.glyphs()) {
                left = Math.min(left, glyph.x());
                top = Math.min(top, glyph.y());
                right = Math.max(right, glyph.x() + glyph.width());
                bottom = Math.max(bottom, glyph.y() + lineHeight);
            }
            double contentWidth = Math.max(1.0D, right - left);
            double contentHeight = Math.max(1.0D, bottom - top);
            double availableWidth = Math.max(1.0D, canvasWidth - FIT_CONTENT_MARGIN);
            double availableHeight = Math.max(1.0D, canvasHeight - FIT_CONTENT_MARGIN);
            contentZoom = Mth.clamp(Math.min(availableWidth / contentWidth, availableHeight / contentHeight), MIN_ZOOM, MAX_ZOOM);
            cameraX = (left + right) / 2.0D;
            cameraY = (top + bottom) / 2.0D;
        }
    }

    private enum ResizeCorner {
        TOP_LEFT,
        TOP_RIGHT,
        BOTTOM_LEFT,
        BOTTOM_RIGHT
    }

{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
    private record ViewportGlyphCache(
            long contentRevision,
            int spaceWidth,
            int lineHeight,
            double minimumX,
            double minimumY,
            double maximumX,
            double maximumY,
            int screenWidth,
            int screenHeight,
            SFMDrawCanvasDocumentIndex.VisibleSlice slice,
            ResolvedViewportGlyphs cacheHit
    ) {
        private boolean matches(
                long contentRevision,
                int spaceWidth,
                int lineHeight,
                double minimumX,
                double minimumY,
                double maximumX,
                double maximumY,
                int screenWidth,
                int screenHeight
        ) {
            return this.contentRevision == contentRevision
                    && this.spaceWidth == spaceWidth
                    && this.lineHeight == lineHeight
                    && Double.compare(this.minimumX, minimumX) == 0
                    && Double.compare(this.minimumY, minimumY) == 0
                    && Double.compare(this.maximumX, maximumX) == 0
                    && Double.compare(this.maximumY, maximumY) == 0
                    && this.screenWidth == screenWidth
                    && this.screenHeight == screenHeight;
        }
    }

{% if features.dev_119 and features.dev_explorer_editor %}
    public record SymbolHit(
            SFMSymbolHoverIdentity.TextGlyphRange range,
            int glyphOrdinal,
            String semanticKind,
            int navigationUtf16Offset,
            Optional<String> semanticRegionId,
            Optional<String> semanticFingerprint,
            long semanticGeneration
    ) {
        public SymbolHit {
            Objects.requireNonNull(range, "range");
            if (glyphOrdinal < 0) throw new IllegalArgumentException("glyphOrdinal must not be negative");
            if (semanticKind == null || semanticKind.isBlank()) {
                throw new IllegalArgumentException("semanticKind must not be blank");
            }
            if (navigationUtf16Offset < 0) {
                throw new IllegalArgumentException("navigationUtf16Offset must not be negative");
            }
            semanticRegionId = Objects.requireNonNull(semanticRegionId, "semanticRegionId");
            semanticRegionId.ifPresent(value -> {
                if (value.isBlank()) throw new IllegalArgumentException("semanticRegionId must not be blank");
            });
            semanticFingerprint = Objects.requireNonNull(semanticFingerprint, "semanticFingerprint");
            semanticFingerprint.ifPresent(value -> {
                if (value.isBlank()) throw new IllegalArgumentException("semanticFingerprint must not be blank");
            });
            if (semanticRegionId.isPresent() != semanticFingerprint.isPresent()) {
                throw new IllegalArgumentException(
                        "A semantic-map region and fingerprint must either both be present or both be absent");
            }
            if (semanticGeneration < 0) {
                throw new IllegalArgumentException("semanticGeneration must not be negative");
            }
        }

        public SymbolHit(SFMSymbolHoverIdentity.TextGlyphRange range, int glyphOrdinal) {
            this(range, glyphOrdinal, "identifier", range.utf16Start(), Optional.empty(), Optional.empty(), 0);
        }

        public SymbolHit(
                SFMSymbolHoverIdentity.TextGlyphRange range,
                int glyphOrdinal,
                String semanticKind,
                int navigationUtf16Offset
        ) {
            this(range, glyphOrdinal, semanticKind, navigationUtf16Offset, Optional.empty(), Optional.empty(), 0);
        }
    }
{% endif %}

{% if features.dev_explorer_editor %}
    public record SpatialLayoutSnapshot(
            SFMDrawCanvasDocumentIndex index,
            int lineHeight,
            long generation,
            String fingerprint,
            int viewportWidth,
            int viewportHeight,
            SFMSpatialSemanticContract.Camera camera
    ) {
        public SpatialLayoutSnapshot {
            Objects.requireNonNull(index, "index");
            if (lineHeight <= 0) throw new IllegalArgumentException("lineHeight must be positive");
            if (generation < 0) throw new IllegalArgumentException("generation must not be negative");
            if (fingerprint == null || fingerprint.isBlank()) {
                throw new IllegalArgumentException("fingerprint must not be blank");
            }
            if (viewportWidth <= 0 || viewportHeight <= 0) {
                throw new IllegalArgumentException("viewport must be positive");
            }
            Objects.requireNonNull(camera, "camera");
        }
    }
{% endif %}

    private record ResolvedViewportGlyphs(
            SFMDrawCanvasDocumentIndex.VisibleSlice slice,
            boolean rebuilt
    ) {
    }

    private record SelectionHighlightCache(
            long contentRevision,
            long cursorFingerprint,
            List<SFMDrawCanvasModel.CanvasGlyph> visibleGlyphs,
            double cameraX,
            double cameraY,
            double zoom,
            int lineHeight,
            List<CanvasRect> highlights
    ) {
        private SelectionHighlightCache {
            Objects.requireNonNull(visibleGlyphs, "visibleGlyphs");
            highlights = List.copyOf(highlights);
        }

        private boolean matches(
                long contentRevision,
                long cursorFingerprint,
                List<SFMDrawCanvasModel.CanvasGlyph> visibleGlyphs,
                double cameraX,
                double cameraY,
                double zoom,
                int lineHeight
        ) {
            return this.contentRevision == contentRevision
                    && this.cursorFingerprint == cursorFingerprint
                    && this.visibleGlyphs == visibleGlyphs
                    && Double.compare(this.cameraX, cameraX) == 0
                    && Double.compare(this.cameraY, cameraY) == 0
                    && Double.compare(this.zoom, zoom) == 0
                    && this.lineHeight == lineHeight;
        }
    }

{% else %}
{% endif %}
{% endcase %}
    record CanvasRect(
            double left,
            double top,
            double right,
            double bottom
    ) {
        public boolean isEmpty() {
            return left >= right || top >= bottom;
        }

        public boolean covers(
                double left,
                double top,
                double right,
                double bottom
        ) {
            return this.left <= left
                   && this.top <= top
                   && this.right >= right
                   && this.bottom >= bottom;
        }
    }

{% case minecraft_version %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "26.1.2" %}
{% when "1.19.2", "1.19.4", "1.21.1" %}
{% if features.inspection_workspace or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% if features.dev_explorer_editor %}
    record TextHighlightRow(
            int line,
            String lineText,
            int startUtf16,
            int endUtf16
    ) {
        TextHighlightRow {
            if (line < 0) throw new IllegalArgumentException("Highlight line must not be negative");
            Objects.requireNonNull(lineText, "lineText");
            if (startUtf16 < 0 || endUtf16 < startUtf16 || endUtf16 > lineText.length()) {
                throw new IllegalArgumentException("Highlight UTF-16 bounds lie outside the line");
            }
        }
    }
{% endif %}

{% else %}
{% endif %}
{% endcase %}
    private interface ToggleReader {
        boolean get();
    }

    private interface ToggleWriter {
        void set(boolean value);
    }

    private static class CanvasFocusTarget extends Button {
        private final boolean showWhenFocused;

{% case minecraft_version %}
{% when "1.19.2" %}
{% when "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
        @MCVersionDependentBehaviour
{% endcase %}
        public CanvasFocusTarget(
                int x,
                int y,
                int width,
                int height,
                boolean showWhenFocused
        ) {
{% case minecraft_version %}
{% when "1.19.2" %}
            super(x, y, width, height, Component.empty(), button -> { });
{% when "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
            super(x, y, width, height, Component.empty(), button -> { }, Button.DEFAULT_NARRATION);
{% endcase %}
            this.showWhenFocused = showWhenFocused;
        }

        @Override
{% case minecraft_version %}
{% when "26.1.2" %}
        @MCVersionDependentBehaviour
        protected void extractContents(
                GuiGraphicsExtractor guiGraphics,
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
        @MCVersionDependentBehaviour
        public void renderWidget(
                GuiGraphics guiGraphics,
{% when "1.19.4" %}
        @MCVersionDependentBehaviour
        public void renderWidget(
{% if targets.mc_1_21_1 %}
                GuiGraphics poseStack,
{% else %}
                PoseStack poseStack,
{% endif %}
{% when "1.19.2" %}
        public void renderButton(
{% if targets.mc_1_21_1 %}
                GuiGraphics poseStack,
{% else %}
                PoseStack poseStack,
{% endif %}
{% endcase %}
                int mouseX,
                int mouseY,
                float partialTick
        ) {
            if (showWhenFocused && isFocused()) {
{% case minecraft_version %}
{% when "1.19.4" %}
                fill(poseStack, this.getX(), this.getY(), this.getX() + this.width, this.getY() + 1, FOCUS_BORDER);
                fill(poseStack, this.getX(), this.getY() + this.height - 1, this.getX() + this.width, this.getY() + this.height, FOCUS_BORDER);
                fill(poseStack, this.getX(), this.getY(), this.getX() + 1, this.getY() + this.height, FOCUS_BORDER);
                fill(poseStack, this.getX() + this.width - 1, this.getY(), this.getX() + this.width, this.getY() + this.height, FOCUS_BORDER);
{% when "1.19.2" %}
                fill(poseStack, this.x, this.y, this.x + this.width, this.y + 1, FOCUS_BORDER);
                fill(poseStack, this.x, this.y + this.height - 1, this.x + this.width, this.y + this.height, FOCUS_BORDER);
                fill(poseStack, this.x, this.y, this.x + 1, this.y + this.height, FOCUS_BORDER);
                fill(poseStack, this.x + this.width - 1, this.y, this.x + this.width, this.y + this.height, FOCUS_BORDER);
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
                guiGraphics.fill( this.getX(), this.getY(), this.getX() + this.width, this.getY() + 1, FOCUS_BORDER);
                guiGraphics.fill( this.getX(), this.getY() + this.height - 1, this.getX() + this.width, this.getY() + this.height, FOCUS_BORDER);
                guiGraphics.fill( this.getX(), this.getY(), this.getX() + 1, this.getY() + this.height, FOCUS_BORDER);
                guiGraphics.fill( this.getX() + this.width - 1, this.getY(), this.getX() + this.width, this.getY() + this.height, FOCUS_BORDER);
{% endcase %}
            }
        }

        @Override
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
{% when "26.1.2" %}
        @MCVersionDependentBehaviour
{% endcase %}
        public boolean mouseClicked(
{% case minecraft_version %}
{% when "26.1.2" %}
                MouseButtonEvent event,
                boolean doubleClick
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
                double mouseX,
                double mouseY,
                int button
{% endcase %}
        ) {
            return false;
        }

        @Override
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
{% when "26.1.2" %}
        @MCVersionDependentBehaviour
{% endcase %}
        public boolean keyPressed(
{% case minecraft_version %}
{% when "26.1.2" %}
                KeyEvent event
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
                int keyCode,
                int scanCode,
                int modifiers
{% endcase %}
        ) {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
{% when "26.1.2" %}
            int keyCode = event.key();
{% endcase %}
            return keyCode == GLFW.GLFW_KEY_SPACE
                   || keyCode == GLFW.GLFW_KEY_ENTER
                   || keyCode == GLFW.GLFW_KEY_KP_ENTER;
        }
    }
{% if targets.mc_1_21_1 and features.inspection_workspace %}
    @ca.teamdman.sfm.common.util.MCVersionDependentBehaviour
    private static void fill(GuiGraphics graphics, int left, int top, int right, int bottom, int color) {
        graphics.fill(left, top, right, bottom, color);
    }
    private static void pushCanvasScissor(GuiGraphics graphics, int left, int top, int right, int bottom) {
        SFMScissorStack.pushGui(graphics, left, top, right, bottom);
    }
    private static void popCanvasScissor(GuiGraphics graphics) {
        graphics.disableScissor();
    }
{% else %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
    private static void pushCanvasScissor(PoseStack graphics, int left, int top, int right, int bottom) {
        SFMScissorStack.pushGui(graphics, left, top, right, bottom);
    }
    private static void popCanvasScissor(PoseStack graphics) {
        SFMScissorStack.pop();
    }
{% else %}
{% endcase %}
{% endif %}

}
