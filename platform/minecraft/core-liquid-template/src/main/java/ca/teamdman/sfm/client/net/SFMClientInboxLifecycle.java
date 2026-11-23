{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_inbox %}
package ca.teamdman.sfm.client.net;

import ca.teamdman.sfm.common.event_bus.SFMSubscribeEvent;
import ca.teamdman.sfm.common.util.SFMDist;
import net.minecraftforge.event.TickEvent;

/** Drops local inbox subscriptions after logout, dimension change, or LAN publication. */
public final class SFMClientInboxLifecycle {
    private SFMClientInboxLifecycle() {
    }

    @SFMSubscribeEvent(SFMDist.CLIENT)
    public static void onClientTick(TickEvent.ClientTickEvent event) {
        if (event.phase == TickEvent.Phase.END) {
            SFMClientInboxTransport.observeCurrentWorld();
        }
    }
}
