{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.workspace_panel_reopening or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.workspace;

import java.util.Objects;

/** Exact workspace and source identity used to revalidate a typed panel recipe. */
public record SFMPanelReopenContext(
        SFMScreenMultiplexer workspace,
        SFMWorkspacePanelId sourcePanelId
) {
    public SFMPanelReopenContext {
        Objects.requireNonNull(workspace);
        Objects.requireNonNull(sourcePanelId);
    }
}
