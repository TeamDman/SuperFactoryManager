{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.game_puppet_runtime %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Performs and observes the integrated server's real LAN-publication transition. */
public final class PublishIntegratedServerToLanPuppetAction implements SFMPuppetAction {
    @Override
    public String description() {
        return "publish the integrated server to LAN";
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        return runtime.publishIntegratedServerToLan();
    }
}
