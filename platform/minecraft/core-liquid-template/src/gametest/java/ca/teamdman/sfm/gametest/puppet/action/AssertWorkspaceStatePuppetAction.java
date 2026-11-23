{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.game_puppet_runtime and features.workspace_focus_tracking and features.workspace_panel_measurement %}
{% project_file_if features.workspace_panel_metadata and features.workspace_panels and features.workspace_stack_controls %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

public record AssertWorkspaceStatePuppetAction(
        int totalEntries,
        int visibleEntries,
        int focusedSlotEntries,
        String expectedFocusedNarration,
        int expectedFocusedScale
) implements SFMPuppetAction {
    public AssertWorkspaceStatePuppetAction {
        if (totalEntries < 0 || visibleEntries < 0 || focusedSlotEntries < 0) {
            throw new IllegalArgumentException("Workspace counts must not be negative");
        }
        if (expectedFocusedScale < -1) {
            throw new IllegalArgumentException("Expected workspace scale must be -1 or non-negative");
        }
    }

    @Override
    public String description() {
        return "assert workspace state entries=" + totalEntries + " visible=" + visibleEntries;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.assertWorkspaceState(
                totalEntries,
                visibleEntries,
                focusedSlotEntries,
                expectedFocusedNarration,
                expectedFocusedScale
        );
        return true;
    }
}
