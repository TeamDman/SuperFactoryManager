{% project_file_if features.dev_core or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.dev_core %}
{% project_file_if features.dev_119 or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Writes a machine-readable terminal witness and checks optional text constraints. */
public record WriteTerminalContentPuppetAction(
        String artifactName,
        String requiredText,
        String forbiddenText
) implements SFMPuppetAction {
    @Override
    public String description() {
        return "write terminal content artifact " + artifactName;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.writeTerminalContent(artifactName, requiredText, forbiddenText);
        return true;
    }
}
