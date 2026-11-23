{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_presentation_actions or features.terminal_remote or features.terminal_vox_runtime %}
package ca.teamdman.sfm.client.terminal;

import java.util.Objects;

/** The two independently selected axes that are applied as one atomic request. */
public record SFMTerminalPresentationSelection(
        SFMTerminalRendererId rendererId,
        SFMTerminalTransportId transportId
) {
    public static final SFMTerminalPresentationSelection DEFAULT =
            new SFMTerminalPresentationSelection(
                    SFMTerminalRendererId.RUST_CPU_FONTDUE,
                    SFMTerminalTransportId.FULL_PNG);

    public SFMTerminalPresentationSelection {
        Objects.requireNonNull(rendererId, "rendererId");
        Objects.requireNonNull(transportId, "transportId");
    }

    public SFMTerminalPresentationSelection withRenderer(SFMTerminalRendererId renderer) {
        return new SFMTerminalPresentationSelection(renderer, transportId);
    }

    public SFMTerminalPresentationSelection withTransport(SFMTerminalTransportId transport) {
        return new SFMTerminalPresentationSelection(rendererId, transport);
    }

    public String label() {
        return rendererId.wireId() + " / " + transportId.wireId();
    }
}
