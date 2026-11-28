{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.dev_119 or features.dev_explorer_editor or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.context;

import java.util.Objects;
import java.util.Optional;

/** Immutable workspace/focus witness passed to every contributor in one capture. */
public record SFMContextCaptureRequest(
        long captureGeneration,
        long workspaceGeneration,
        long focusGeneration,
        Optional<SFMContextOriginId> focusedOriginId
) {
    public SFMContextCaptureRequest {
        if (captureGeneration < 0 || workspaceGeneration < 0 || focusGeneration < 0) {
            throw new IllegalArgumentException("Capture generations must not be negative");
        }
        focusedOriginId = Objects.requireNonNull(focusedOriginId, "focusedOriginId");
    }
}
