{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_explorer_editor and features.dev_core and features.dev_119 %}
{% project_file_if features.dev_119 and features.dev_core %}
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
