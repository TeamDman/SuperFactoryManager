{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.command_palette and features.file_explorer and features.game_puppet_runtime and features.release_review %}
{% project_file_if features.screen_diagnostics and features.workspace_notifications and features.workspace_panels %}
{% project_file_if features.workspace_focus_tracking or features.workspace_panel_actions or features.workspace_stack_controls %}
package ca.teamdman.sfm.gametest.puppet.definition;

import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;
import ca.teamdman.sfm.properties.SFMProperties;
import net.minecraft.network.chat.Component;

/** Opt-in three-run experiment, with file-controlled pauses to apply a reload between runs. */
@SFMGamePuppet(timeoutTicks = 20 * 60 * 60)
public final class GameTestHotswapRoundTripGamePuppet {
    public static void run(SFMGamePuppetHelper puppet) {
        String testName = SFMProperties.requiredGamePuppetGameTest().value();
        puppet.createFreshFlatWorld();
        for (int phase = 0; phase < 3; phase++) {
            puppet.runGameTest(testName);
            puppet.captureGameTestOrbit("hotswap-phase-" + phase, 1,
                    Component.literal("Completed fixture after reload phase " + phase));
            if (phase < 2) puppet.exploreReviewInteractively();
        }
    }
}
