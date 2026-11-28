{% project_file_if features.dev_core %}
package ca.teamdman.sfm.gametest.puppet;

{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.screen.file_explorer.SFMFileExplorerSnapshot;
{% endif %}
{% if features.dev_core or features.dev_119 %}
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspaceAxis;
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.terminal.SFMTerminalInteractionPuppetProbe;
{% endif %}
{% endif %}
{% endif %}
import ca.teamdman.sfm.gametest.SFMGameTestDefinition;
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% if features.dev_legacy_review %}
import ca.teamdman.sfm.client.screen.file_explorer.SFMFileExplorerSnapshot;
{% endif %}
{% if features.dev_legacy_review %}
import ca.teamdman.sfm.client.screen.file_explorer.SFMFileExplorerSource;
{% endif %}
{% endcase %}
import net.minecraft.client.gui.screens.Overlay;
import net.minecraft.core.BlockPos;
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
import net.minecraft.core.Direction;
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
import net.minecraft.network.chat.Component;

{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
import java.util.List;

{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
public interface ISFMGamePuppetRuntime {
    boolean createFreshFlatWorld();

    /** Identifier of the puppet-owned disposable save. */
    String puppetWorldId();

    /** Mark this client for an immediate handoff after the current action returns. */
    void yieldToUser();

    /** Return once a fresh GameTest has a structure and tracker; do not wait for completion. */
    boolean startGameTestForUser(String testName);

{% case minecraft_version %}
{% when "1.19.2" %}
    /** Publishes the owned integrated server to LAN and waits for the live state transition. */
    boolean publishIntegratedServerToLan();

    /** Starts one GameTest and returns once its tracker and structure are available. */
    boolean startGameTest(String testName);

    /** Starts one puppet-owned GameTest definition that is not part of ordinary test discovery. */
    boolean startGameTest(SFMGameTestDefinition testDefinition);

    /** Waits for the GameTest previously started by this puppet. */
    boolean waitForGameTest(String testName);

{% when "1.19.4" %}
    /** Publishes the owned integrated server to LAN and waits for the live state transition. */
    boolean publishIntegratedServerToLan();

    /** Starts one GameTest and returns once its tracker and structure are available. */
    boolean startGameTest(String testName);

    /** Starts one puppet-owned GameTest definition that is not part of ordinary test discovery. */
    boolean startGameTest(SFMGameTestDefinition testDefinition);

    /** Waits for the GameTest previously started by this puppet. */
    boolean waitForGameTest(String testName);

{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
    boolean runGameTest(String testName);


    /** Begin another fixture run in the same disposable world, after the previous run finishes. */
    void prepareGameTest();


    void positionOrbitCamera(BlockPos localTarget, double radius, double height, double angleRadians);

    void positionGameTestOrbitCamera(double angleRadians);


    void positionForBlockUse(BlockPos localTarget);

    void useBlock(BlockPos localTarget);

{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
    /** Aim at one point on the visible Touch Display face without OS pointer input. */
{% if features.dev_119 %}
    void positionForTouchDisplayFace(BlockPos localTarget, Direction face, double u, double v);
{% endif %}

    /** Send a normal client gameplay use packet with the specified face hit. */
{% if features.dev_119 %}
    void pressTouchDisplayFace(BlockPos localTarget, Direction face, double u, double v);
{% endif %}

    /** Resolve a fixture-local position using the active GameTest origin. */
    BlockPos absoluteGameTestPos(BlockPos localTarget);

{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
    boolean isScreen(Class<?> expectedType);

    String currentScreenName();
{% if features.dev_core %}

    boolean openCommandPalette();
{% endif %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}

    /** Places command text in the real palette input without submitting it. */
{% if features.dev_core %}
    void setCommandPaletteInput(String command);
{% endif %}

    /** Submits the real palette input through the same path as Enter. */
{% if features.dev_core %}
    void submitCommandPalette();
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
{% if features.dev_core %}

    void executeCommandPalette(String command);
{% endif %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}

    void pressScreenKey(int keyCode, int modifiers);

    /** Delivers one BMP character through Forge's ordinary screen-character event path. */
    void typeScreenCharacter(char character, int modifiers);
{% if features.dev_core %}

    void exerciseCommandPaletteViewport();
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    void assertFormerTerminalStartButtonRoutesToTerminal();
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    boolean isFormerTerminalStartButtonRoutingReady();
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core %}

    void assertActionChoice(List<String> expectedCommands);
{% endif %}
{% if features.dev_core %}

    void clickActionChoice(String command);
{% endif %}
{% if features.dev_core and features.dev_explorer_editor and features.dev_119 %}

    void assertWorkspaceState(
            int totalEntries,
            int visibleEntries,
            int focusedSlotEntries,
            String expectedFocusedNarration,
            int expectedFocusedScale
    );
{% endif %}
{% if features.dev_core and features.dev_119 %}

    void assertWorkspacePanelExtentComparison(
            int firstPanelIndex,
            int secondPanelIndex,
            SFMWorkspaceAxis axis,
            int expectedComparison
    );
{% endif %}
{% if features.dev_core and features.dev_119 %}

    void assertWorkspacePanelInstancesDistinct(int firstPanelIndex, int secondPanelIndex);
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    void openTerminal();
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    void executeTerminal(String command);
{% endif %}
{% endif %}
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% if features.dev_core %}
{% if features.dev_core %}

    void openTerminal();
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_core %}

    void executeTerminal(String command);
{% endif %}
{% endif %}
{% endcase %}

    /** Requests server-side cancellation without closing the Rust session. */
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}
    void cancelTerminal();
{% endif %}
{% endif %}
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% if features.dev_core %}
{% if features.dev_core %}
    void cancelTerminal();
{% endif %}
{% endif %}
{% endcase %}

    /** Stops and restarts only the Rust server process owned by SFM, then reconnects the panel. */
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}
    void restartRustTerminalServer();
{% endif %}
{% endif %}
{% endif %}

    /** Activates the disconnected panel's focused Start/Retry widget with Space. */
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}
    void startRustTerminalThroughUi();
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    void typeTerminalText(String text);
{% endif %}
{% endif %}
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% if features.dev_core %}
{% if features.dev_core %}
    void restartRustTerminalServer();
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_core %}

    void typeTerminalText(String text);
{% endif %}
{% endif %}
{% endcase %}

    /** Places deterministic text in the clipboard and exercises the terminal Ctrl+V path. */
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}
    void pasteTerminalText(String text);
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    SFMTerminalInteractionPuppetProbe.TextRange locateTerminalText(String exactText);
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    SFMTerminalInteractionPuppetProbe.Observation observeTerminalInteraction(
            String rendererId,
            String transportId
    );
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    void dragTerminalRange(SFMTerminalInteractionPuppetProbe.TextRange range, boolean reverse);
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    void copyTerminalSelection(boolean rightClick);
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    String terminalClipboard();
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    void pasteTerminalTextByRightClick(String text);
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    boolean isTerminalPasteWarningOpen();
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    String terminalPasteWarningText();
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    boolean terminalPasteWarningCancelFocused();
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    boolean terminalContentHasExactLine(String line);
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    void writeTerminalInteractionEvidence(String artifactName, String evidence);
{% endif %}
{% endif %}
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% if features.dev_core %}
{% if features.dev_core %}
    void pasteTerminalText(String text);
{% endif %}
{% endif %}
{% endcase %}

    /** Writes the current terminal text and validates optional content witnesses. */
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}
    void writeTerminalContent(String artifactName, String requiredText, String forbiddenText);
{% endif %}
{% endif %}
{% endif %}

    /** Validates bounded Vox push invariants and writes their machine-readable evidence. */
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}
    void assertTerminalPushEvidence(String artifactName, boolean reconnectExpected);
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    boolean assertTerminalPropertiesEvidence(
            String artifactName,
            String expectedRendererId,
            String expectedTransportId,
            String expectedSurfaceMode,
            String expectedFontMode,
            String expectedCellsMode,
            Integer expectedConfiguredGuiScale,
            Integer expectedPanelGuiScaleOverride,
            String expectedRejectionCode,
            boolean retainedFrameExpected
    );
{% endif %}
{% endif %}
{% endif %}

    /**
     * Scrolls toward and clicks one real +/-/auto control in the focused
     * terminal-properties panel. Returns false while another rendered frame is
     * needed after scrolling the control toward the viewport.
     */
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}
    boolean clickTerminalPropertiesControl(String operation);
{% endif %}
{% endif %}
{% endif %}

    /**
     * Samples one already-pushed presentation without polling and writes typed
     * content plus renderer/transport/native-frame evidence.
     */
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}
    void assertTerminalPresentationEvidence(
            String artifactName,
            String rendererId,
            String transportId,
            String requiredContentLine,
            boolean initialDefaultExpected,
            boolean freshPresentationExpected,
            boolean panelResizeExpected
    );
{% endif %}
{% endif %}
{% endif %}

    /** Selects one presentation axis through the panel's real click/keyboard UI path. */
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}
    void selectTerminalPresentationThroughUi(boolean rendererAxis, String optionId);
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    void clickTerminal();
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    void dragTerminal();
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    void resizeTerminal(int columns, int rows);
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    void scrollTerminal(double delta);
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}

    void pressTerminalKey(int keyCode);
{% endif %}
{% endif %}
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% if features.dev_core %}
{% if features.dev_core %}
    void writeTerminalContent(String artifactName, String requiredText, String forbiddenText);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_core %}

    void clickTerminal();
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_core %}

    void dragTerminal();
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_core %}

    void resizeTerminal(int columns, int rows);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_core %}

    void scrollTerminal(double delta);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_core %}

    void pressTerminalKey(int keyCode);
{% endif %}
{% endif %}
{% endcase %}

    /** Sends one terminal key press/release pair with a GLFW modifier mask. */
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}
    default void pressTerminalKey(int keyCode, int modifiers) {
        pressTerminalKey(keyCode);
    }
{% endif %}
{% endif %}
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% if features.dev_core %}
{% if features.dev_core %}
    default void pressTerminalKey(int keyCode, int modifiers) {
        pressTerminalKey(keyCode);
    }
{% endif %}
{% endif %}
{% endcase %}

    /** Sends a key directly to the Rust PTY without applying SFM focus gestures. */
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core and features.dev_119 %}
{% if features.dev_core %}
{% if features.dev_119 %}
    void pressTerminalKeyDirect(int keyCode, int modifiers);
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_explorer_editor and features.dev_core %}

    void pressFileExplorerKey(int keyCode);
{% endif %}
{% if features.dev_explorer_editor and features.dev_core %}

    void setFileExplorerSnapshot(SFMFileExplorerSnapshot snapshot);
{% endif %}
{% if features.dev_explorer_editor and features.dev_core %}

    boolean isFileExplorerOpen();
{% endif %}
{% if features.dev_explorer_editor and features.dev_core %}

    void deliverFileExplorerDropFixture();
{% endif %}
{% if features.dev_explorer_editor and features.dev_core and features.dev_119 %}

    void clickFileExplorerRow(int visibleRowIndex);
{% endif %}
{% if features.dev_explorer_editor and features.dev_core and features.dev_119 %}

    void assertFileExplorerWorkspace(
            int panelCount,
            String expectedRootName,
            String expectedViewerPath,
            String expectedViewerText,
            boolean rememberOrRequireViewerIdentity
    );
{% endif %}
{% if features.dev_explorer_editor and features.dev_core and features.dev_119 %}

    void assertFileExplorerPreviewFocus(boolean previewFocused);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% if features.dev_core %}
{% if features.dev_core %}
    void pressTerminalKeyDirect(int keyCode, int modifiers);
{% endif %}
{% endif %}
{% if features.dev_legacy_review and features.dev_core %}

    void pressFileExplorerKey(int keyCode);
{% endif %}
{% if features.dev_legacy_review and features.dev_core %}

    void setFileExplorerSnapshot(SFMFileExplorerSnapshot snapshot);
{% endif %}
{% if features.dev_legacy_review and features.dev_core %}

    void openFileExplorer(SFMFileExplorerSource source);
{% endif %}
{% if features.dev_legacy_review and features.dev_core %}

    boolean isFileExplorerOpen();
{% endif %}
{% if features.dev_legacy_review and features.dev_core %}

    void deliverFileExplorerDropFixture();
{% endif %}
{% if features.dev_legacy_review and features.dev_core %}

    void clickFileExplorerRow(int visibleRowIndex);
{% endif %}
{% if features.dev_legacy_review and features.dev_core %}

    void assertFileExplorerWorkspace(
            int panelCount,
            String expectedRootName,
            String expectedViewerPath,
            String expectedViewerText,
            boolean rememberOrRequireViewerIdentity
    );
{% endif %}
{% endcase %}

    boolean isOverlay(Class<? extends Overlay> expectedType);

    boolean capture(String captureName, Component caption);

{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
    /** Captures the rendered frame without suppressing HUD and Forge overlay rendering. */
    boolean captureWithHud(String captureName, Component caption);

    /** Stages one bounded, portable evidence artifact for durable preview publication. */
    void writeArtifact(
            String artifactName,
            SFMGamePuppetArtifactFormat format,
            String contents
    );

{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
    void closeScreen();

    void closeScreenNaturally();
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core and features.dev_119 %}

    boolean clickWorkspacePanel(int panelIndex);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% if features.dev_core %}

    boolean clickWorkspacePanel(int panelIndex);
{% endif %}
{% endcase %}
{% if features.dev_core %}

    void openFalsifiedInventoryTimeline();
{% endif %}
{% if features.dev_core %}

    void seekFalsifiedInventoryTimeline(int timestep);
{% endif %}
{% if features.dev_core %}

    void seekFalsifiedInventoryKeyframePosition(double position);
{% endif %}
{% if features.dev_core %}

    void seekFalsifiedInventoryElapsedTicks(double ticks);
{% endif %}
{% if features.dev_core %}

    void jumpFalsifiedInventoryKeyframe(int direction);
{% endif %}
{% if features.dev_core %}

    void dragFalsifiedInventoryTimeline(int fromTimestep, int toTimestep);
{% endif %}

    void openManagerProgramEditor();
{% if features.dev_core %}

    void openColorInput(boolean toSide);
{% endif %}
{% if features.dev_core %}

    void setColorInputHueSaturation(double hue, double saturation);
{% endif %}
{% if features.dev_core %}

    void setColorInputValue(double value);
{% endif %}
{% if features.dev_core %}

    void adjustColorInputChannel(int channel, int direction, int clicks);
{% endif %}
{% if features.dev_core %}

    void selectColorInputRecent(int index);
{% endif %}
{% if features.dev_core %}

    void resetColorInput();
{% endif %}
{% if features.dev_core %}

    void setColorInputHex(String hex, boolean rgbaOrder);
{% endif %}
{% if features.dev_core %}

    void confirmColorInput();
{% endif %}
}
