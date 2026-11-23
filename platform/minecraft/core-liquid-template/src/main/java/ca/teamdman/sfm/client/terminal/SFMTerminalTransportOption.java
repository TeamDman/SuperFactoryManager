{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_presentation_actions or features.terminal_remote or features.terminal_vox_runtime %}
package ca.teamdman.sfm.client.terminal;

import java.util.Objects;

/** Cached transport selector row for the currently requested renderer. */
public record SFMTerminalTransportOption(
        SFMTerminalTransportId id,
        boolean supported,
        String unavailableReason) {
    public SFMTerminalTransportOption {
        Objects.requireNonNull(id, "id");
        unavailableReason = unavailableReason == null ? "" : unavailableReason;
    }

    public String label() {
        return id.wireId()
                + (supported ? "" : " (unavailable: " + unavailableReason + ")");
    }
}
