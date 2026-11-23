{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_control_cli and features.game_puppet_runtime and features.screen_diagnostics %}
{% project_file_if features.workspace_focus_tracking and features.workspace_panel_actions and features.workspace_panel_measurement %}
{% project_file_if features.workspace_panel_metadata and features.workspace_panels and features.workspace_stack_controls %}
package ca.teamdman.sfm.gametest.puppet.definition;

import ca.teamdman.sfm.client.screen.workspace.SFMScreenMultiplexer;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;
import net.minecraft.ChatFormatting;
import net.minecraft.client.gui.screens.LoadingOverlay;
import net.minecraft.network.chat.Component;

/**
 * Self-orchestrating visible witness for the external live-game control CLI.
 * The puppet launches {@code sfm.exe invoke sfm:panel/open sfm:size_display}
 * asynchronously; no operator or Teamy Terminal companion action is required.
 */
@SFMGamePuppet
public final class TitleScreenExternalCliSizeDisplayGamePuppet {
    private TitleScreenExternalCliSizeDisplayGamePuppet() {
    }

    public static void run(SFMGamePuppetHelper puppet) {
        puppet.waitForOverlayToNotBePresent(LoadingOverlay.class);
        puppet.waitTicks(20);
        puppet.invokeExternalCliSizeDisplay();
        puppet.waitForScreen(SFMScreenMultiplexer.class);
        puppet.assertWorkspaceState(1, 1, 1, "size-display: logical size", -1);
        puppet.capture(
                "external-cli-size-display",
                Component.literal("SFM ")
                        .withStyle(ChatFormatting.GOLD)
                        .append(Component.literal(
                                "The external sfm.exe selected this game and opened sfm:size_display through the registered action executor."
                        ))
        );
        puppet.closeScreenNaturally();
    }
}
