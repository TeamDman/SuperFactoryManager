{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.command_palette and features.editor_document_panels and features.game_puppet_runtime %}
{% project_file_if features.trajectory_panels and features.workspace_panel_lookup %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.client.history.chamber.SFMDecimalNumberingTrajectoryController;
import ca.teamdman.sfm.client.history.replay.SFMTemporalReplayArchive;
import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Chooses the exact source/source replay from the visible constrained command palette. */
public final class ClickTemporalExactReplayChoicePuppetAction implements SFMPuppetAction {
    @Override
    public String description() {
        return "click exact temporal replay choice";
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        SFMDecimalNumberingTrajectoryController controller =
                SFMTemporalReplayPuppetSupport.requireController();
        String sourceBoundary = SFMTemporalReplayPuppetSupport.realInputSourceBoundary(controller);
        runtime.clickActionChoice(SFMTemporalReplayPuppetSupport.command(
                controller,
                SFMTemporalReplayArchive.ReplayMode.EXACT_REPLAY,
                sourceBoundary
        ));
        return true;
    }
}
