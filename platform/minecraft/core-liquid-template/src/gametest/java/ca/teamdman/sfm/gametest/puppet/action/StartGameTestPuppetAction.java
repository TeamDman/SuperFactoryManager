{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.game_puppet_runtime %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Starts a GameTest while allowing later client actions to run before it completes. */
public record StartGameTestPuppetAction(String testName) implements SFMPuppetAction {
    @Override
    public String description() {
        return "start GameTest " + testName;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        return runtime.startGameTest(testName);
    }
}
