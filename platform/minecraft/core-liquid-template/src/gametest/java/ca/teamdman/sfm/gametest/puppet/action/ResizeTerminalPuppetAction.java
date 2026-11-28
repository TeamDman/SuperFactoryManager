{% project_file_if features.dev_core or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.dev_core %}
{% project_file_if features.dev_119 or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Requests a deterministic logical resize through the visible Rust terminal panel. */
public record ResizeTerminalPuppetAction(int columns, int rows) implements SFMPuppetAction {
    @Override
    public String description() {
        return "resize terminal to " + columns + "x" + rows;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.resizeTerminal(columns, rows);
        return true;
    }
}
