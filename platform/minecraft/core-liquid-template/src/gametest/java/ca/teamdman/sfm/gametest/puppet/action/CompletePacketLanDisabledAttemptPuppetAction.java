{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.game_puppet_runtime and features.multiplayer_packets and features.packet_transport_private %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;
import ca.teamdman.sfm.gametest.tests.general.PacketLanDisabledGameTest;

/** Releases the server fixture after the terminal has exposed its disabled result. */
public final class CompletePacketLanDisabledAttemptPuppetAction implements SFMPuppetAction {
    @Override
    public String description() {
        return "complete the LAN-disabled terminal attempt";
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        PacketLanDisabledGameTest.markTerminalAttemptComplete();
        return true;
    }
}
