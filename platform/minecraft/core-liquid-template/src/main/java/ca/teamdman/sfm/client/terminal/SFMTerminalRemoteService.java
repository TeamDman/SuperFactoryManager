{% project_file_if features.terminal_remote or features.terminal_vox_runtime or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_properties or features.terminal_remote or features.terminal_vox_runtime or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
package ca.teamdman.sfm.client.terminal;

import java.util.Optional;
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
import java.util.List;
import java.util.function.Consumer;
{% endcase %}

/** Optional remote-terminal capability kept free of the Vox generated API. */
public interface SFMTerminalRemoteService extends SFMTerminalService, AutoCloseable {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
    /** Request a non-blocking connection attempt for a panel that is already open. */
    void requestConnect();

    boolean isConnected();

    boolean isConnecting();

    Optional<String> failureMessage();

    /**
     * Captures lifecycle fields as one UI observation. Implementations with a
     * shared transport lock must override this default and read every field
     * while holding that lock.
     */
    default SFMTerminalConnectionSnapshot connectionSnapshot() {
        return new SFMTerminalConnectionSnapshot(
                isConnected(),
                isConnecting(),
                canPresentRetainedFrame(),
                interactionEpoch(),
                failureMessage());
    }

{% endcase %}
    boolean resize(int columns, int rows);

{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
    /** Resize logical cells and declare the physical panel target separately. */
    default boolean resize(int columns, int rows, int panelWidth, int panelHeight) {
        return resize(columns, rows);
    }

    /** Resize with zero meaning automatic font fitting and a positive value meaning exact pixels. */
    default boolean resize(int columns, int rows, int panelWidth, int panelHeight, int fontPixelSize) {
        return resize(columns, rows, panelWidth, panelHeight);
    }

    /**
     * Resize while preserving which tuning axes are automatic versus explicit.
     * The effective dimensions remain suitable for legacy backends; typed Vox
     * backends override this method to transmit both the modes and values.
     */
    default boolean resize(
            SFMTerminalTuningSettings requested,
            SFMTerminalTuningSettings.Effective effective
    ) {
        return resize(
                effective.columns(),
                effective.rows(),
                effective.surfaceWidth(),
                effective.surfaceHeight(),
                effective.fontPixelSize()
        );
    }

    /** Latest typed resize/tuning rejection; independent from connection health. */
    default Optional<SFMTerminalTuningRejection> tuningFailure() {
        return Optional.empty();
    }

    /** True until the latest typed resize/tuning request is accepted or rejected. */
    default boolean tuningPending() {
        return false;
    }

    default Optional<String> tuningFailureMessage() {
        return tuningFailure().map(rejection -> rejection.error().message());
    }

    /** Latest accepted Rust-raster stream diagnostics, when this backend exposes them. */
    default Optional<SFMTerminalPresentationDiagnostics> presentationDiagnostics() {
        return Optional.empty();
    }

{% if features.terminal_keyboard_input %}
    boolean sendKey(int keyCode, int modifiers, boolean pressed, boolean repeat);
{% endif %}

{% if features.terminal_keyboard_input %}
    boolean sendText(String text);
{% endif %}

{% if features.terminal_keyboard_input %}
    boolean sendMouse(int x, int y, int buttons, int button, boolean pressed, boolean motion,
                      int wheelX, int wheelY);
{% endif %}

    /**
     * Send mouse input and report whether a child TUI consumed it. Legacy test
     * doubles behave like an ordinary shell unless they override this seam.
     */
{% if features.terminal_keyboard_input %}
    default boolean sendMouse(
            int x,
            int y,
            int buttons,
            int button,
            boolean pressed,
            boolean motion,
            int wheelX,
            int wheelY,
            Consumer<SFMTerminalInputDisposition> completion
    ) {
        boolean accepted = sendMouse(x, y, buttons, button, pressed, motion, wheelX, wheelY);
        if (accepted) completion.accept(SFMTerminalInputDisposition.NO_CHANGE);
        return accepted;
    }
{% endif %}

    /** Latest Rust-authoritative selection, independent from raster publication. */
{% if features.terminal_clipboard %}
    default Optional<SFMTerminalSelection> selection() {
        return Optional.empty();
    }
{% endif %}

    /**
     * Monotonic client-side identity for the currently connected remote
     * terminal. Pending confirmations must be discarded when this changes.
     */
    default long interactionEpoch() {
        return 0L;
    }

    /** Atomically copy and clear the Rust-owned selection without rerasterizing unchanged glyphs. */
{% if features.terminal_clipboard %}
    default boolean copySelection(Consumer<SFMTerminalCopyResult> completion) {
        return false;
    }
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
    boolean sendKey(int keyCode, int modifiers, boolean pressed, boolean repeat);
{% endcase %}

{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
    /** Paste immediately when safe, or return an opaque confirmation identity for multiline text. */
{% if features.terminal_clipboard %}
    default boolean pasteWithGuard(String text, Consumer<SFMTerminalPasteResult> completion) {
        return false;
    }
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
    boolean sendText(String text);
{% endcase %}

{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
    /** Release exactly one retained multiline paste after explicit Java-side confirmation. */
{% if features.terminal_clipboard %}
{% if features.terminal_paste_confirmation %}
    default boolean pasteWithoutGuard(
            String text,
            String approvedContentId,
            Consumer<SFMTerminalPasteResult> completion
    ) {
        return false;
    }
{% endif %}
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
    boolean sendMouse(int x, int y, int buttons, int button, boolean pressed, boolean motion,
                      int wheelX, int wheelY);
{% endcase %}

    Optional<SFMTerminalFrame> latestFrame();

{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
    /** Cached server/Java intersection shown by this panel's renderer selector. */
    default List<SFMTerminalRendererOption> rendererOptions() {
        return List.of();
    }

    /** Cached server/Java intersection shown by this panel's transport selector. */
    default List<SFMTerminalTransportOption> transportOptions() {
        return List.of();
    }

    /** Latest user renderer request, including while a full resync is pending. */
    default String requestedRendererId() {
        return "";
    }

    /** Latest user request, including while its replacement stream awaits a full resync. */
    default String requestedTransportId() {
        return "";
    }

    /** Renderer of the last accepted frame; stable during an in-flight switch. */
    default Optional<String> activeRendererId() {
        return Optional.empty();
    }

    /** Transport of the last accepted frame; remains stable during an in-flight switch. */
    default Optional<String> activeTransportId() {
        return Optional.empty();
    }

    default SFMTerminalPresentationTransitionState presentationState() {
        return new SFMTerminalPresentationTransitionState(
                SFMTerminalPresentationSelection.DEFAULT, Optional.empty(), Optional.empty());
    }

    /** Requests a non-blocking atomic presentation replacement without replacing the PTY/session. */
    default SFMTerminalPresentationChangeResult requestRenderer(String rendererId) {
        return SFMTerminalPresentationChangeResult.rejected(
                "Terminal renderer selection is unavailable");
    }

    /** Requests a non-blocking atomic presentation replacement without replacing the PTY/session. */
    default SFMTerminalPresentationChangeResult requestTransport(String transportId) {
        return SFMTerminalPresentationChangeResult.rejected(
                "Terminal transport selection is unavailable");
    }

    /** True while an empty latest-frame handoff may reuse the renderer's current texture. */
    default boolean canPresentRetainedFrame() {
        return isConnected();
    }

{% endcase %}
    int logicalWidth();

    int logicalHeight();

    String contentForAutomation();

{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
    /** Optional machine-readable proof supplied by push-capable transports. */
    default String assertPushEvidenceForAutomation(boolean reconnectExpected) {
        throw new IllegalStateException("Terminal service does not expose push evidence");
    }

{% endcase %}
    boolean cancel();

    void reconnect();

    @Override
    void close();
}
