{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_theme and features.command_palette and features.file_explorer and features.game_puppet_runtime %}
{% project_file_if features.icon_rules and features.item_picker and features.theme_preview_rules and features.workspace_panel_actions %}
{% project_file_if features.workspace_panels %}
{% project_file_if features.screen_diagnostics or features.workspace_panel_measurement or features.workspace_panel_metadata or features.workspace_widget_hosts %}
package ca.teamdman.sfm.gametest.puppet.definition;
import ca.teamdman.sfm.gametest.puppet.*;
import net.minecraft.client.gui.screens.LoadingOverlay;
@SFMGamePuppet(viewportProfile=SFMGamePuppetViewportProfile.REVIEW_READINESS,timeoutTicks=20*10*60)
public final class TitleScreenItemstackPreviewRulesResumeGamePuppet {
    public static void run(SFMGamePuppetHelper puppet) {
        puppet.waitForOverlayToNotBePresent(LoadingOverlay.class);puppet.waitTicks(20);puppet.exerciseItemstackPreviewRules(true);
    }
}
