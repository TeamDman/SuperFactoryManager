{% project_file_if features.game_puppet_runtime %}
{% project_file_if features.screen_diagnostics or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.workspace_panels %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.client.screen.workspace.diagnostic.SFMSizeDisplayWorkspace;
import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;
import net.minecraft.client.Minecraft;

/** Puppet-only adapter for the composable size-display proof. */
public record OpenSizeDisplayPuppetAction(
        SFMSizeDisplayWorkspace.Allocation allocation
) implements SFMPuppetAction {
    @Override
    public String description() {
        return "open size display " + allocation.name().toLowerCase();
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        Minecraft minecraft = Minecraft.getInstance();
        minecraft.setScreen(SFMSizeDisplayWorkspace.create(minecraft.screen, allocation));
        return true;
    }
}
