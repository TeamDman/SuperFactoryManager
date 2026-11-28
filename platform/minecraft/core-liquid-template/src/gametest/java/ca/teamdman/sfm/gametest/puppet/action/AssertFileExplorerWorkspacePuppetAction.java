{% project_file_if features.dev_explorer_editor or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.dev_core %}
{% project_file_if features.dev_legacy_review or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_119 or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

public record AssertFileExplorerWorkspacePuppetAction(
        int panelCount,
        String expectedRootName,
        String expectedViewerPath,
        String expectedViewerText,
        boolean rememberOrRequireViewerIdentity
) implements SFMPuppetAction {
    @Override public String description() { return "assert integrated file explorer workspace state"; }
    @Override public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.assertFileExplorerWorkspace(panelCount, expectedRootName, expectedViewerPath,
                expectedViewerText, rememberOrRequireViewerIdentity);
        return true;
    }
}
