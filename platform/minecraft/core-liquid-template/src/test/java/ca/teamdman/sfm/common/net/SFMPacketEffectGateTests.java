{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_inbox or features.client_program_signing or features.multiplayer_packets or features.packet_transport_private %}
package ca.teamdman.sfm.common.net;

import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

class SFMPacketEffectGateTests {
    @Test
    void permitsOnlyPrivateIntegratedWorldOwnedByLocalPlayer() {
        assertTrue(SFMPacketEffectGate.allowsPrivateIntegratedWorld(true, false, true));

        assertFalse(SFMPacketEffectGate.allowsPrivateIntegratedWorld(false, false, true));
        assertFalse(SFMPacketEffectGate.allowsPrivateIntegratedWorld(true, true, true));
        assertFalse(SFMPacketEffectGate.allowsPrivateIntegratedWorld(true, false, false));
        assertFalse(SFMPacketEffectGate.allowsPrivateIntegratedWorld(false, true, false));
    }
}
