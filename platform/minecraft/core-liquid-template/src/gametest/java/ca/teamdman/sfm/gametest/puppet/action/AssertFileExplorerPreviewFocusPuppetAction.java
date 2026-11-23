{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.file_explorer and features.game_puppet_runtime and features.workspace_focus_tracking %}
{% project_file_if features.workspace_panel_lookup and features.workspace_panel_measurement and features.workspace_panels %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Asserts whether the explorer or its owned preview slot has workspace focus. */
public record AssertFileExplorerPreviewFocusPuppetAction(boolean previewFocused) implements SFMPuppetAction {
    @Override
    public String description() {
        return "assert file explorer preview focus=" + previewFocused;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.assertFileExplorerPreviewFocus(previewFocused);
        return true;
    }
}
