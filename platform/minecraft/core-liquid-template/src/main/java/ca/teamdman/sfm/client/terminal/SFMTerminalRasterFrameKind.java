{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_presentation_actions or features.terminal_remote or features.terminal_vox_runtime %}
package ca.teamdman.sfm.client.terminal;

/** Complete replacement versus base-dependent packed dirty regions. */
public enum SFMTerminalRasterFrameKind {
    FULL,
    DIRTY_REGIONS
}
