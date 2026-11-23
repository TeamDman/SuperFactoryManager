{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.game_puppet_runtime and features.terminal_clipboard %}
{% project_file_if features.terminal_vox_runtime and features.workspace_panels and features.workspace_widget_hosts %}
{% project_file_if features.workspace_focus_tracking or features.workspace_panel_actions %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.client.terminal.SFMTerminalInteractionPuppetProbe;
import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Copies through the real panel callback and proves exact clipboard/clear behavior without raster work. */
public final class CopyTerminalSelectionPuppetAction implements SFMPuppetAction {
    private final String artifactName;
    private final String rendererId;
    private final String transportId;
    private final String expectedText;
    private final boolean rightClick;
    private SFMTerminalInteractionPuppetProbe.Observation before;

    public CopyTerminalSelectionPuppetAction(
            String artifactName,
            String rendererId,
            String transportId,
            String expectedText,
            boolean rightClick
    ) {
        this.artifactName = artifactName;
        this.rendererId = rendererId;
        this.transportId = transportId;
        this.expectedText = expectedText;
        this.rightClick = rightClick;
    }

    @Override
    public String description() {
        return (rightClick ? "right-click" : "Ctrl+C") + " terminal selection copy";
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        if (before == null) {
            before = runtime.observeTerminalInteraction(rendererId, transportId);
            if (before.selection().isEmpty()) {
                throw new IllegalStateException("Terminal copy evidence began without a selection");
            }
            runtime.copyTerminalSelection(rightClick);
            return false;
        }
        SFMTerminalInteractionPuppetProbe.Observation after =
                runtime.observeTerminalInteraction(rendererId, transportId);
        boolean clipboardMatches = expectedText.equals(runtime.terminalClipboard());
        if (after.selection().isPresent() || !clipboardMatches) return false;
        runtime.writeTerminalInteractionEvidence(
                artifactName,
                SFMTerminalInteractionPuppetProbe.copyArtifact(
                        before, after, clipboardMatches, rightClick));
        return true;
    }
}
