{% project_file_if features.file_explorer or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.game_puppet_runtime %}
{% project_file_if features.legacy_file_explorer or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.workspace_panels or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.client.screen.file_explorer.SFMFileExplorerSnapshot;
import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

public record SetFileExplorerSnapshotPuppetAction(
        SFMFileExplorerSnapshot snapshot
) implements SFMPuppetAction {
    @Override
    public String description() {
        return "set file explorer snapshot to " + snapshot.state();
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.setFileExplorerSnapshot(snapshot);
        return true;
    }
}
