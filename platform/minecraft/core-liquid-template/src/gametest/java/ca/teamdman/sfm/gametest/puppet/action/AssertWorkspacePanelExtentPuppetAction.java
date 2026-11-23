{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.game_puppet_runtime and features.workspace_panel_lookup and features.workspace_panel_measurement %}
{% project_file_if features.workspace_panels %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.client.screen.workspace.SFMWorkspaceAxis;
import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

public record AssertWorkspacePanelExtentPuppetAction(
        int firstPanelIndex,
        int secondPanelIndex,
        SFMWorkspaceAxis axis,
        int expectedComparison
) implements SFMPuppetAction {
    public AssertWorkspacePanelExtentPuppetAction {
        if (firstPanelIndex < 0 || secondPanelIndex < 0) {
            throw new IllegalArgumentException("Workspace panel indices must not be negative");
        }
        if (expectedComparison < -1 || expectedComparison > 1) {
            throw new IllegalArgumentException("Expected comparison must be -1, 0, or 1");
        }
    }

    @Override
    public String description() {
        return "assert workspace panel extent comparison " + firstPanelIndex + " " + expectedComparison
                + " " + secondPanelIndex + " on " + axis;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.assertWorkspacePanelExtentComparison(
                firstPanelIndex,
                secondPanelIndex,
                axis,
                expectedComparison);
        return true;
    }
}
