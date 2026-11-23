{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.game_puppet_runtime and features.terminal_properties %}
{% project_file_if features.workspace_panels and features.workspace_widget_hosts %}
{% project_file_if features.terminal_local or features.terminal_remote or features.terminal_vox_runtime %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

public record AssertTerminalPropertiesEvidencePuppetAction(
        String artifactName,
        String expectedRendererId,
        String expectedTransportId,
        String expectedSurfaceMode,
        String expectedFontMode,
        String expectedCellsMode,
        Integer expectedConfiguredGuiScale,
        Integer expectedPanelGuiScaleOverride,
        String expectedRejectionCode,
        boolean retainedFrameExpected
) implements SFMPuppetAction {
    @Override
    public String description() {
        return "assert terminal properties evidence " + artifactName;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        return runtime.assertTerminalPropertiesEvidence(
                artifactName,
                expectedRendererId,
                expectedTransportId,
                expectedSurfaceMode,
                expectedFontMode,
                expectedCellsMode,
                expectedConfiguredGuiScale,
                expectedPanelGuiScaleOverride,
                expectedRejectionCode,
                retainedFrameExpected);
    }
}
