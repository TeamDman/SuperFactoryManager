{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.client_control_cli and features.client_overlay_scenes %}
{% project_file_if features.game_puppet_runtime and features.trajectory_panels and features.workspace_counterfactuals %}
package ca.teamdman.sfm.gametest.puppet.definition;

import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetViewportProfile;

/** Self-orchestrating natural proof for the reusable non-pausing overlay slice. */
@SFMGamePuppet(
        viewportProfile = SFMGamePuppetViewportProfile.FIXED_1280X720_AUTO,
        timeoutTicks = 20 * 20 * 60
)
public final class InWorldHistoryGraphOverlayGamePuppet {
    private InWorldHistoryGraphOverlayGamePuppet() {
    }

    public static void run(SFMGamePuppetHelper puppet) {
        puppet.createFreshFlatWorld();
        puppet.waitTicks(40);
        puppet.exerciseHistoryGraphOverlay();
    }
}
