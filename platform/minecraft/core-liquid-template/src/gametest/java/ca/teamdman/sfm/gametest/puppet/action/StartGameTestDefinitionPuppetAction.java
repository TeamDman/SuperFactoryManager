{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.game_puppet_runtime %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.SFMGameTestDefinition;
import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Starts a fixture owned by one game puppet rather than ordinary GameTest discovery. */
public record StartGameTestDefinitionPuppetAction(
        SFMGameTestDefinition testDefinition
) implements SFMPuppetAction {
    @Override
    public String description() {
        return "start puppet-owned GameTest " + testDefinition.testName();
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        return runtime.startGameTest(testDefinition);
    }
}
