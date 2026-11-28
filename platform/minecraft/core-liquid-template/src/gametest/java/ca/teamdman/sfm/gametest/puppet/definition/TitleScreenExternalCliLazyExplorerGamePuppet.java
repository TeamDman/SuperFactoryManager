{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_119 and features.dev_core and features.dev_explorer_editor %}
{% project_file_if features.dev_119 and features.dev_explorer_editor and features.dev_core %}
{% project_file_if features.dev_119 and features.dev_explorer_editor %}
{% project_file_if features.dev_119 and features.dev_core %}
package ca.teamdman.sfm.gametest.puppet.definition;

import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetViewportProfile;
import net.minecraft.client.gui.screens.LoadingOverlay;

/**
 * Self-orchestrating live proof for typed selections, child relations, the
 * heterogeneous lazy explorer, and the direct external {@code sfm explorer}
 * control surface.
 */
@SFMGamePuppet(viewportProfile = SFMGamePuppetViewportProfile.GUI_SCALE_MATRIX)
public final class TitleScreenExternalCliLazyExplorerGamePuppet {
    private TitleScreenExternalCliLazyExplorerGamePuppet() {
    }

    public static void run(SFMGamePuppetHelper puppet) {
        puppet.waitForOverlayToNotBePresent(LoadingOverlay.class);
        puppet.waitTicks(20);
        puppet.invokeExternalCliLazyExplorer();
        puppet.openCommandPalette();
        puppet.executeCommandPalette(
                "sfm action invoke sfm:explorer/location/edit focused right"
        );
        puppet.waitTicks(SFMGamePuppetHelper.RENDER_SETTLE_TICKS);
        puppet.capture(
                "07-explorer-location-editor",
                net.minecraft.network.chat.Component.literal(
                        "The explorer header shows its exact canonical location; the same value opens in the preferred editor through the shared right-panel placement."
                )
        );
        puppet.closeScreenNaturally();
    }
}
