{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_presentation_actions or features.terminal_remote or features.terminal_vox_runtime %}
package ca.teamdman.sfm.client.terminal;

import java.util.Objects;

/** Cached renderer selector row for the currently requested transport. */
public record SFMTerminalRendererOption(
        SFMTerminalRendererId id,
        SFMTerminalRasterizationOwner rasterizationOwner,
        boolean supported,
        String unavailableReason
) {
    public SFMTerminalRendererOption {
        Objects.requireNonNull(id, "id");
        Objects.requireNonNull(rasterizationOwner, "rasterizationOwner");
        unavailableReason = unavailableReason == null ? "" : unavailableReason;
    }

    public String label() {
        return id.wireId() + " [" + rasterizationOwner.wireId() + "]"
                + (supported ? "" : " (unavailable: " + unavailableReason + ")");
    }
}
