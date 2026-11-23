{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_frame_language and features.client_frame_render and features.client_inbox %}
{% project_file_if features.client_manager and features.client_program_actions and features.client_program_reads %}
{% project_file_if features.game_puppet_runtime and features.gametest_sides and features.terminal_frame_metadata %}
{% project_file_if features.terminal_keyboard_input and features.touch_display and features.touch_display_terminal_mount %}
{% project_file_if features.terminal_properties or features.terminal_remote or features.terminal_vox_runtime %}
package ca.teamdman.sfm.gametest.puppet.definition;

import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetViewportProfile;
import ca.teamdman.sfm.gametest.tests.general.TouchDisplayTerminalIntegrationGameTest;
import ca.teamdman.sfm.gametest.tests.general.TouchDisplayTerminalVisualControl;

/** File-driven P10 world-pixel proof. Never discovered by ambient run-all GameTests. */
@SFMGamePuppet(viewportProfile = SFMGamePuppetViewportProfile.COMMON_RESPONSIVE, timeoutTicks = 20 * 60 * 15)
public final class InWorldTouchDisplayTerminalGamePuppet {
    private InWorldTouchDisplayTerminalGamePuppet() {}

    public static void run(SFMGamePuppetHelper puppet) {
        var control = new TouchDisplayTerminalVisualControl();
        var fixture = new TouchDisplayTerminalIntegrationGameTest(control);
        puppet.createFreshFlatWorld();
        puppet.startGameTest(fixture);
        puppet.waitTicks(20);
        puppet.exploreTouchDisplayTerminalInteractively(control);
        puppet.waitForGameTest(fixture.testName());
    }
}
