{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_presentation_actions or features.terminal_properties or features.terminal_remote or features.terminal_tuning_actions or features.terminal_vox_runtime %}
package ca.teamdman.sfm.client.terminal;

/** Stable SFM copy of the structured Vox terminal error discriminator. */
public enum SFMTerminalErrorCode {
    INVALID_REQUEST,
    UNSUPPORTED_CAPABILITY,
    SESSION_NOT_FOUND,
    CAPACITY_EXCEEDED,
    CANCELLED,
    DISCONNECTED,
    INTERNAL
}
