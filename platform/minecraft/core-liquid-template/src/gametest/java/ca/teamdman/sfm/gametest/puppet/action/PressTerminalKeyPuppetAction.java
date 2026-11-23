{% project_file_if features.client_actions or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.game_puppet_runtime %}
{% project_file_if features.terminal_keyboard_input or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.workspace_panels %}
{% project_file_if features.workspace_widget_hosts or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.terminal_local or features.terminal_remote or features.terminal_vox_runtime %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

public record PressTerminalKeyPuppetAction(int keyCode, int modifiers) implements SFMPuppetAction {
    public PressTerminalKeyPuppetAction(int keyCode) {
        this(keyCode, 0);
    }

    @Override
    public String description() {
        return "press terminal key " + keyCode + " with modifiers " + modifiers;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.pressTerminalKey(keyCode, modifiers);
        return true;
    }
}
