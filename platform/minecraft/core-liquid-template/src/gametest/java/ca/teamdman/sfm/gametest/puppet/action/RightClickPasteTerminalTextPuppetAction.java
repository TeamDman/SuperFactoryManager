{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.game_puppet_runtime and features.terminal_clipboard %}
{% project_file_if features.workspace_panels and features.workspace_widget_hosts %}
{% project_file_if features.terminal_remote or features.terminal_vox_runtime %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Uses Minecraft's clipboard plus the ordinary-shell right-click branch. */
public record RightClickPasteTerminalTextPuppetAction(String text) implements SFMPuppetAction {
    @Override
    public String description() {
        return "right-click paste terminal text";
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.pasteTerminalTextByRightClick(text);
        return true;
    }
}
