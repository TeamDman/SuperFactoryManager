{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.game_puppet_runtime and features.multiplayer_packets and features.packet_transport_private %}
{% project_file_if features.packet_values %}
package ca.teamdman.sfm.gametest.puppet.definition;

import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetViewportProfile;

/** Explicitly selected normal remote client; never part of ambient GameTest discovery. */
@SFMGamePuppet(viewportProfile = SFMGamePuppetViewportProfile.COMMON_RESPONSIVE,
        timeoutTicks = 20 * 60 * 15)
public final class MultiplayerPacketBoundaryGamePuppet {
    private MultiplayerPacketBoundaryGamePuppet() {
    }

    public static void run(SFMGamePuppetHelper puppet) {
        puppet.remoteMultiplayerPacketBoundary();
    }
}
