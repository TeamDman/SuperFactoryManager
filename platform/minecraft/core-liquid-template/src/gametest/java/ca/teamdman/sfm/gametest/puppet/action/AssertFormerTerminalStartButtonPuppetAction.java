{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.game_puppet_runtime and features.terminal_server_lifecycle %}
{% project_file_if features.workspace_panels and features.workspace_widget_hosts %}
{% project_file_if features.terminal_remote or features.terminal_vox_runtime %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Proves loaded terminal pixels cannot activate the former disconnected button. */
public record AssertFormerTerminalStartButtonPuppetAction() implements SFMPuppetAction {
    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        if (!runtime.isFormerTerminalStartButtonRoutingReady()) return false;
        runtime.assertFormerTerminalStartButtonRoutesToTerminal();
        return true;
    }

    @Override
    public String description() {
        return "assert former terminal Start/Retry coordinates route to terminal input";
    }
}
