{% project_file_if features.game_puppet_runtime and features.workspace_panels %}
package ca.teamdman.sfm.gametest.puppet.action;
import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;
public record SetColorInputValuePuppetAction(double value) implements SFMPuppetAction {
    @Override public String description() { return "mouse-select colour value " + value; }
    @Override public boolean tick(ISFMGamePuppetRuntime runtime) { runtime.setColorInputValue(value); return true; }
}
