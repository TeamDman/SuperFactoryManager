{% project_file_unless targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.game_puppet_runtime and features.legacy_file_explorer and features.workspace_panels %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.client.screen.workspace.SFMScreenMultiplexer;
import ca.teamdman.sfm.client.screen.file_explorer.SFMFileExplorerSource;
import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;

public final class OpenFileExplorerPuppetAction implements SFMPuppetAction {
    private final SFMFileExplorerSource source;
    private boolean requested;
    private int ticks;

    public OpenFileExplorerPuppetAction(SFMFileExplorerSource source) {
        this.source = source;
    }

    @Override
    public String description() {
        return "open file explorer for " + source.displayName();
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        if (!requested) {
            requested = true;
            runtime.openFileExplorer(source);
        }
        if (runtime.isScreen(SFMScreenMultiplexer.class) && runtime.isFileExplorerOpen()) return true;
        if (++ticks > SFMGamePuppetHelper.SCREEN_TIMEOUT_TICKS) {
            throw new IllegalStateException("Timed out waiting for file explorer");
        }
        return false;
    }
}
