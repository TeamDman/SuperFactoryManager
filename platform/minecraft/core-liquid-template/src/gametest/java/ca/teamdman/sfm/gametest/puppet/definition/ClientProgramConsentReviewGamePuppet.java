{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.client_frame_language and features.client_frame_render %}
{% project_file_if features.client_manager and features.client_program_consent and features.client_screen_actions %}
{% project_file_if features.command_palette and features.confirmation_review_callbacks and features.game_puppet_runtime %}
{% project_file_if features.touch_display and features.workspace_panel_actions and features.workspace_panel_lookup %}
{% project_file_if features.workspace_panel_measurement and features.workspace_panels and features.workspace_widget_hosts %}
package ca.teamdman.sfm.gametest.puppet.definition;

import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetViewportProfile;

/** File-driven review UI acceptance, deliberately separate from the screen-free runtime tests. */
@SFMGamePuppet(viewportProfile = SFMGamePuppetViewportProfile.COMMON_RESPONSIVE, timeoutTicks = 20 * 60 * 15)
public final class ClientProgramConsentReviewGamePuppet {
    private ClientProgramConsentReviewGamePuppet() {}
    public static void run(SFMGamePuppetHelper puppet) {
        InWorldTouchDisplayExploratoryGamePuppet.declare(puppet, true);
    }
}
