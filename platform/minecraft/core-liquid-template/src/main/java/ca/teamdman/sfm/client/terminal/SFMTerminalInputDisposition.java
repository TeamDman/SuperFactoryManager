{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_clipboard or features.terminal_keyboard_input %}
package ca.teamdman.sfm.client.terminal;

/** Transport-neutral disposition of one authoritative terminal input event. */
public enum SFMTerminalInputDisposition {
    FORWARDED,
    SELECTION_CHANGED,
    NO_CHANGE
}
