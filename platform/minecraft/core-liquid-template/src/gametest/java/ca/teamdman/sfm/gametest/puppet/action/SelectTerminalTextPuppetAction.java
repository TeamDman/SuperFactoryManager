{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.game_puppet_runtime and features.terminal_clipboard %}
{% project_file_if features.terminal_vox_runtime and features.workspace_panels and features.workspace_widget_hosts %}
{% project_file_if features.workspace_focus_tracking or features.workspace_panel_actions %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.client.terminal.SFMTerminalInteractionPuppetProbe;
import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Selects a deterministic visible cell range and proves selection-only work stays off the raster path. */
public final class SelectTerminalTextPuppetAction implements SFMPuppetAction {
    private final String artifactName;
    private final String rendererId;
    private final String transportId;
    private final String exactText;
    private final boolean reverse;
    private SFMTerminalInteractionPuppetProbe.TextRange range;
    private SFMTerminalInteractionPuppetProbe.Observation before;

    public SelectTerminalTextPuppetAction(
            String artifactName,
            String rendererId,
            String transportId,
            String exactText,
            boolean reverse
    ) {
        this.artifactName = artifactName;
        this.rendererId = rendererId;
        this.transportId = transportId;
        this.exactText = exactText;
        this.reverse = reverse;
    }

    @Override
    public String description() {
        return "select deterministic terminal text for " + rendererId + " / " + transportId;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        if (before == null) {
            range = runtime.locateTerminalText(exactText);
            before = runtime.observeTerminalInteraction(rendererId, transportId);
            runtime.dragTerminalRange(range, reverse);
            return false;
        }
        SFMTerminalInteractionPuppetProbe.Observation after =
                runtime.observeTerminalInteraction(rendererId, transportId);
        if (!SFMTerminalInteractionPuppetProbe.matchesSelection(after, range, reverse)) return false;
        runtime.writeTerminalInteractionEvidence(
                artifactName,
                SFMTerminalInteractionPuppetProbe.selectionArtifact(before, after, range, reverse));
        return true;
    }
}
