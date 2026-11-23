{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.game_puppet_runtime and features.workspace_panel_lookup and features.workspace_panel_measurement %}
{% project_file_if features.workspace_panels %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

public record AssertWorkspacePanelInstancesDistinctPuppetAction(
        int firstPanelIndex,
        int secondPanelIndex
) implements SFMPuppetAction {
    public AssertWorkspacePanelInstancesDistinctPuppetAction {
        if (firstPanelIndex < 0 || secondPanelIndex < 0) {
            throw new IllegalArgumentException("Workspace panel indices must not be negative");
        }
    }

    @Override
    public String description() {
        return "assert workspace panel identities differ " + firstPanelIndex + " and " + secondPanelIndex;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.assertWorkspacePanelInstancesDistinct(firstPanelIndex, secondPanelIndex);
        return true;
    }
}
