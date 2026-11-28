{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_core and features.dev_explorer_editor %}
{% project_file_if features.dev_119 and features.dev_core %}
{% project_file_if features.dev_core %}
{% project_file_if features.dev_core or features.dev_119 or features.dev_explorer_editor %}
package ca.teamdman.sfm.gametest.puppet.definition;
import ca.teamdman.sfm.gametest.puppet.*;
import net.minecraft.client.gui.screens.LoadingOverlay;
@SFMGamePuppet(viewportProfile=SFMGamePuppetViewportProfile.REVIEW_READINESS,timeoutTicks=20*10*60)
public final class TitleScreenItemstackPreviewRulesResumeGamePuppet {
    public static void run(SFMGamePuppetHelper puppet) {
        puppet.waitForOverlayToNotBePresent(LoadingOverlay.class);puppet.waitTicks(20);puppet.exerciseItemstackPreviewRules(true);
    }
}
