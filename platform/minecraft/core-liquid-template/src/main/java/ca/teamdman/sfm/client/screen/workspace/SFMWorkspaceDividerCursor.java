{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.workspace_dividers %}
package ca.teamdman.sfm.client.screen.workspace;

/** Cursor affordance selected from the set of divider axes under pointer capture. */
public enum SFMWorkspaceDividerCursor {
    DEFAULT,
    HORIZONTAL_RESIZE,
    VERTICAL_RESIZE,
    RESIZE_BOTH
}
