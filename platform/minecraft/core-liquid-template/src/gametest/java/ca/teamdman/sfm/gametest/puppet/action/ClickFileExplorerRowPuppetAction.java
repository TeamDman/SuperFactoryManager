{% project_file_if features.dev_explorer_editor or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.dev_core %}
{% project_file_if features.dev_legacy_review or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_core or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

public record ClickFileExplorerRowPuppetAction(int visibleRowIndex) implements SFMPuppetAction {
    public ClickFileExplorerRowPuppetAction {
        if (visibleRowIndex < 0) throw new IllegalArgumentException("Visible row index must be non-negative");
    }
    @Override public String description() { return "click file explorer visible row " + visibleRowIndex; }
    @Override public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.clickFileExplorerRow(visibleRowIndex);
        return true;
    }
}
