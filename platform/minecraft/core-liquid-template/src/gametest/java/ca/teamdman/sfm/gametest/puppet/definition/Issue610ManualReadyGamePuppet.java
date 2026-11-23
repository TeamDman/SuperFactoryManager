{% project_file_if targets.mc_1_21_1 and features.game_puppet_runtime and features.issue_610_visual_evidence %}
package ca.teamdman.sfm.gametest.puppet.definition;

import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;
import net.minecraft.core.BlockPos;

/** Create a playable FE comparison fixture, then release this client to its user. */
@SFMGamePuppet(timeoutTicks = 20 * 60 * 5)
public final class Issue610ManualReadyGamePuppet {
    private Issue610ManualReadyGamePuppet() {}

    public static void run(SFMGamePuppetHelper puppet) {
        puppet.createFreshFlatWorld();
        puppet.startGameTestForUser("issue_610_visual_controls_manual_ready");
        puppet.positionIssue610FixtureCamera();
        puppet.yieldToUser();
    }
}
