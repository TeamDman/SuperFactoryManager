{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.game_puppet_runtime %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

public record PressScreenKeyPuppetAction(int keyCode, int modifiers) implements SFMPuppetAction {
    @Override
    public String description() {
        return "press screen key " + keyCode + " modifiers " + modifiers;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.pressScreenKey(keyCode, modifiers);
        return true;
    }
}
