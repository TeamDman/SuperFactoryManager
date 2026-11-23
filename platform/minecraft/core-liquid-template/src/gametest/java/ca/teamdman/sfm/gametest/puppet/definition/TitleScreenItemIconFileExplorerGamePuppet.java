{% project_file_if features.file_explorer or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.game_puppet_runtime %}
{% project_file_if features.icon_rules or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.legacy_file_explorer or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.workspace_panels %}
{% project_file_if features.client_actions or features.client_theme %}
{% project_file_if features.client_theme or features.command_palette %}
package ca.teamdman.sfm.gametest.puppet.definition;

import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;
import net.minecraft.ChatFormatting;
import net.minecraft.client.gui.screens.LoadingOverlay;
import net.minecraft.network.chat.Component;

@SFMGamePuppet
public final class TitleScreenItemIconFileExplorerGamePuppet {
    private TitleScreenItemIconFileExplorerGamePuppet() {
    }

    public static void run(SFMGamePuppetHelper puppet) {
        puppet.waitForOverlayToNotBePresent(LoadingOverlay.class);
        puppet.waitTicks(20);
        puppet.openItemIconGallery();
        puppet.capture("itemstack-icons", caption(
                "Minecraft items identify directories, source/config/archive types, extensionless and unknown files."
        ));
        puppet.pressFileExplorerKey(org.lwjgl.glfw.GLFW.GLFW_KEY_END);
        puppet.capture("missing-item-fallback", caption(
                "An unavailable themed item deterministically falls back to paper without losing its text identity."
        ));
    }

    private static Component caption(String text) {
        return Component.literal("SFM File Icons — ").withStyle(ChatFormatting.GOLD)
                .append(Component.literal(text).withStyle(ChatFormatting.BLACK));
    }
}
