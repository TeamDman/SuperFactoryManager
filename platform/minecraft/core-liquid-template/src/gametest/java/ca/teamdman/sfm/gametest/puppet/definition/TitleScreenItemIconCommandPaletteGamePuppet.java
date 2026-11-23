{% project_file_if features.command_palette %}
{% project_file_if features.developer_tools or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.echo_action %}
{% project_file_if features.file_explorer or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.game_puppet_runtime %}
{% project_file_if features.legacy_file_explorer or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.workspace_panel_actions or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.workspace_panel_reopening or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
package ca.teamdman.sfm.gametest.puppet.definition;

import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;
import net.minecraft.ChatFormatting;
import net.minecraft.client.gui.screens.LoadingOverlay;
import net.minecraft.network.chat.Component;

@SFMGamePuppet
public final class TitleScreenItemIconCommandPaletteGamePuppet {
    private TitleScreenItemIconCommandPaletteGamePuppet() {
    }

    public static void run(SFMGamePuppetHelper puppet) {
        puppet.waitForOverlayToNotBePresent(LoadingOverlay.class);
        puppet.waitTicks(20);
        puppet.openCommandPalette();
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
        puppet.setCommandPaletteInput("sfm action invoke sfm:panel/open sfm:explorer");
        puppet.capture("generic-explorer-action", caption(
                "The generic explorer scene is the sole palette entry point while suggestion rows remain stable and legible."
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
        puppet.setCommandPaletteInput("sfm action invoke sfm:developer/open_");
        puppet.capture("file-action-item", caption(
                "File-explorer actions reuse directory ItemStacks while all suggestion rows remain stable and legible."
{% endcase %}
        ));
        puppet.prepareIncompleteCommandPaletteInput(
                "sfm action invoke sfm:echo",
                "sfm action invoke sfm:echo "
        );
        puppet.capture("echo-required-separator", caption(
                "Activating incomplete Echo inserts exactly one ASCII space; the caret follows it and Execute stays disabled."
        ));
    }

    private static Component caption(String text) {
        return Component.literal("SFM Command Palette — ").withStyle(ChatFormatting.GOLD)
                .append(Component.literal(text).withStyle(ChatFormatting.BLACK));
    }
}
