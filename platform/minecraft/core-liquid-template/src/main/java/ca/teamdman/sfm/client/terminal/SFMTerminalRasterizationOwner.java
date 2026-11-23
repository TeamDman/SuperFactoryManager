{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_presentation_actions or features.terminal_remote or features.terminal_vox_runtime %}
package ca.teamdman.sfm.client.terminal;

import java.util.Arrays;

/** Process boundary that owns the final terminal-cell rasterization step. */
public enum SFMTerminalRasterizationOwner {
    SERVER("server"),
    CLIENT("client");

    private final String wireId;

    SFMTerminalRasterizationOwner(String wireId) {
        this.wireId = wireId;
    }

    public String wireId() {
        return wireId;
    }

    public static SFMTerminalRasterizationOwner fromWireId(String wireId) {
        return Arrays.stream(values())
                .filter(value -> value.wireId.equals(wireId))
                .findFirst()
                .orElseThrow(() -> new IllegalArgumentException(
                        "Unknown terminal rasterization owner: " + wireId));
    }
}
