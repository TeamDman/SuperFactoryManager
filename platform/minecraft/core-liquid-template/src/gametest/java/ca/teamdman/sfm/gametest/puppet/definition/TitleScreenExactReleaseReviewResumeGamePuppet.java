{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.command_palette and features.context_actions and features.editor_document_panels %}
{% project_file_if features.editor_documents and features.file_explorer and features.game_puppet_runtime and features.release_review %}
{% project_file_if features.typed_command_palette and features.workspace_dividers and features.workspace_panel_actions %}
{% project_file_if features.workspace_panels %}
{% project_file_if features.screen_diagnostics or features.workspace_panel_measurement or features.workspace_panel_metadata or features.workspace_widget_hosts %}
package ca.teamdman.sfm.gametest.puppet.definition;

import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetViewportProfile;
import net.minecraft.client.gui.screens.LoadingOverlay;

/** Requires the stage puppet in an earlier JVM; local recovery is removed before reopen. */
@SFMGamePuppet(viewportProfile = SFMGamePuppetViewportProfile.COMMON_RESPONSIVE, timeoutTicks = 20 * 20 * 60)
public final class TitleScreenExactReleaseReviewResumeGamePuppet {
    public static void run(SFMGamePuppetHelper puppet) {
        puppet.waitForOverlayToNotBePresent(LoadingOverlay.class);
        puppet.waitTicks(20);
        puppet.exactReleaseReviewJourney(true);
    }
}
