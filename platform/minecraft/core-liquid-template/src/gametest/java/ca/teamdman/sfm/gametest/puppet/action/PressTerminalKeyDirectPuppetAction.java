{% project_file_if features.dev_core or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.dev_core %}
{% project_file_if features.dev_119 or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Sends a key transition directly to Rust, bypassing SFM's focus gestures. */
public record PressTerminalKeyDirectPuppetAction(int keyCode, int modifiers) implements SFMPuppetAction {
    @Override
    public String description() {
        return "send terminal key directly to Rust";
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.pressTerminalKeyDirect(keyCode, modifiers);
        return true;
    }
}
