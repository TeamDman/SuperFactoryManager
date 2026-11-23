{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.typed_command_palette %}
package ca.teamdman.sfm.client.screen;

/** A temporary action surface which can be dismissed by {@code sfm:palette/close}. */
public interface SFMTransientActionScreen {
    void dismissActionSurface();
}
