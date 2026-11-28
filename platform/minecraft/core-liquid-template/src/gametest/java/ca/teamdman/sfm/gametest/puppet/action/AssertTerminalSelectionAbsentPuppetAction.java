{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_core and features.dev_119 %}
{% project_file_if features.dev_119 %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.client.terminal.SFMTerminalInteractionPuppetProbe;
import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Proves a child mouse-reporting gesture was not converted to host selection. */
public record AssertTerminalSelectionAbsentPuppetAction(
        String artifactName,
        String rendererId,
        String transportId,
        boolean childMouseForwarded
) implements SFMPuppetAction {
    @Override
    public String description() {
        return "assert terminal selection absent after child mouse reporting";
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        SFMTerminalInteractionPuppetProbe.Observation observation =
                runtime.observeTerminalInteraction(rendererId, transportId);
        if (observation.selection().isPresent()) return false;
        runtime.writeTerminalInteractionEvidence(
                artifactName,
                SFMTerminalInteractionPuppetProbe.absentSelectionArtifact(
                        observation, childMouseForwarded));
        return true;
    }
}
