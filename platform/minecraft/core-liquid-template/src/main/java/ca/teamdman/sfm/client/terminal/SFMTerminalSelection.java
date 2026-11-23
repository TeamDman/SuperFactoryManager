{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_clipboard %}
package ca.teamdman.sfm.client.terminal;

/** Transport-neutral inclusive terminal-cell selection owned by the Rust session. */
public record SFMTerminalSelection(int anchorX, int anchorY, int focusX, int focusY) {
}
