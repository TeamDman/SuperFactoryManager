{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_presentation_actions or features.terminal_properties or features.terminal_remote or features.terminal_tuning_actions or features.terminal_vox_runtime %}
package ca.teamdman.sfm.client.terminal;

import java.util.Objects;

/** Structured terminal failure retained independently from generated Vox bindings. */
public record SFMTerminalError(
        SFMTerminalErrorCode code,
        String message,
        boolean retryable,
        long serverSequence
) {
    public SFMTerminalError {
        Objects.requireNonNull(code, "code");
        message = Objects.requireNonNull(message, "message");
    }
}
