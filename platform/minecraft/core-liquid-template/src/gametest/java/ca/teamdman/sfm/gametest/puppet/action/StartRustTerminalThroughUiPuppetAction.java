{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_core and features.dev_119 %}
{% project_file_if features.dev_core %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Proves the disconnected Start/Retry child through the real keyboard path. */
public final class StartRustTerminalThroughUiPuppetAction implements SFMPuppetAction {
    @Override
    public String description() {
        return "start Rust terminal through focused Start/Retry widget";
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.startRustTerminalThroughUi();
        return true;
    }
}
