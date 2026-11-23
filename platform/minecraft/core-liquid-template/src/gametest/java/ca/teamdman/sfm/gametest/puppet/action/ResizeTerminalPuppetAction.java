{% project_file_if features.client_actions or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.game_puppet_runtime and features.workspace_panels %}
{% project_file_if features.workspace_widget_hosts or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.terminal_remote or features.terminal_vox_runtime %}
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
