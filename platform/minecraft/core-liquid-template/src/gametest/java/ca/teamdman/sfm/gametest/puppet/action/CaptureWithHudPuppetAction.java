{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.game_puppet_runtime %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;
import net.minecraft.network.chat.Component;

public record CaptureWithHudPuppetAction(
        String captureName,
        Component caption
) implements SFMPuppetAction {
    @Override
    public String description() {
        return "capture with HUD " + captureName;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        return runtime.captureWithHud(captureName, caption);
    }
}
