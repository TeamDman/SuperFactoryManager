{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_presentation_actions or features.terminal_remote or features.terminal_vox_runtime %}
package ca.teamdman.sfm.client.terminal;

import java.util.Objects;

/** One advertised tuple after intersection with Java's bounded pixel presenters. */
public record SFMTerminalPresentationModeOption(
        SFMTerminalPresentationTuple tuple,
        SFMTerminalRasterEncoding encoding,
        SFMTerminalRasterFrameKind steadyFrameKind,
        int frameContractVersion,
        int maxPixelWidth,
        int maxPixelHeight,
        long maxFrameBytes,
        int maxRegions,
        boolean supported,
        String unavailableReason
) {
    public SFMTerminalPresentationModeOption {
        Objects.requireNonNull(tuple, "tuple");
        Objects.requireNonNull(encoding, "encoding");
        Objects.requireNonNull(steadyFrameKind, "steadyFrameKind");
        unavailableReason = unavailableReason == null ? "" : unavailableReason;
        if (supported && !unavailableReason.isBlank()) {
            throw new IllegalArgumentException("supported mode cannot have an unavailable reason");
        }
        if (!supported && unavailableReason.isBlank()) {
            throw new IllegalArgumentException("unsupported mode must explain why it is unavailable");
        }
    }
}
