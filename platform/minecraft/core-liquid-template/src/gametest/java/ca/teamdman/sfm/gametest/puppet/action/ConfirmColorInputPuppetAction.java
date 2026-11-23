{% project_file_if features.game_puppet_runtime and features.workspace_panels %}
package ca.teamdman.sfm.gametest.puppet.action;
import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;
public final class ConfirmColorInputPuppetAction implements SFMPuppetAction {
    @Override public String description() { return "confirm typed colour input"; }
    @Override public boolean tick(ISFMGamePuppetRuntime runtime) { runtime.confirmColorInput(); return true; }
}
