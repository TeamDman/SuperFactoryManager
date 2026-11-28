{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_core and features.dev_119 %}
{% project_file_if features.dev_core %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

public record ClickTerminalPropertiesControlPuppetAction(
        String operation
) implements SFMPuppetAction {
    @Override
    public String description() {
        return "click terminal properties control " + operation;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        return runtime.clickTerminalPropertiesControl(operation);
    }
}
