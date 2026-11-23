{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.command_palette and features.game_puppet_runtime %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

import java.util.List;

public record AssertActionChoicePuppetAction(List<String> expectedCommands) implements SFMPuppetAction {
    public AssertActionChoicePuppetAction {
        expectedCommands = List.copyOf(expectedCommands);
    }

    @Override
    public String description() {
        return "assert constrained command palette " + expectedCommands;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.assertActionChoice(expectedCommands);
        return true;
    }
}
