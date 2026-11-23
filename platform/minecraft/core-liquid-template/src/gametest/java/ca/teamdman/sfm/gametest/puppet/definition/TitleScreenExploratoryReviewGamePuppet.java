{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.command_palette and features.file_explorer and features.game_puppet_runtime and features.release_review %}
{% project_file_if features.screen_diagnostics and features.workspace_notifications and features.workspace_panels %}
{% project_file_if features.workspace_focus_tracking or features.workspace_panel_actions or features.workspace_stack_controls %}
package ca.teamdman.sfm.gametest.puppet.definition;

import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetViewportProfile;
import net.minecraft.client.gui.screens.LoadingOverlay;

/** Opt-in adaptive exploration, not an unattended passing acceptance script. */
@SFMGamePuppet(viewportProfile = SFMGamePuppetViewportProfile.REVIEW_READINESS, timeoutTicks = 20 * 60 * 60)
public final class TitleScreenExploratoryReviewGamePuppet {
    public static void run(SFMGamePuppetHelper puppet) {
        puppet.waitForOverlayToNotBePresent(LoadingOverlay.class);
        puppet.waitTicks(20);
        puppet.exploreReviewInteractively();
    }
}
