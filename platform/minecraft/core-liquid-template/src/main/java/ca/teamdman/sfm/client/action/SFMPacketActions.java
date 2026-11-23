{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.packet_actions %}
{% project_file_if features.multiplayer_packets or features.packet_transport_private %}
package ca.teamdman.sfm.client.action;

import ca.teamdman.sfm.SFM;
import ca.teamdman.sfm.client.registry.SFMClientActions;
import ca.teamdman.sfm.common.registry.SFMDeferredRegister;
import ca.teamdman.sfm.common.registry.SFMRegistryObject;
import net.minecraftforge.eventbus.api.IEventBus;

/** Registered client-action contributor for the Slice A packet control surface. */
public final class SFMPacketActions {
    private static final SFMDeferredRegister<SFMClientAction<?>> REGISTERER =
            SFMClientActions.createContributor(SFM.MOD_ID);

{% if features.packet_transport_private %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMPacketListAction> LIST =
            REGISTERER.register("packet/list", SFMPacketListAction::new);

    public static final SFMRegistryObject<SFMClientAction<?>, SFMPacketSendAction> SEND =
            REGISTERER.register("packet/send", SFMPacketSendAction::new);

{% endif %}
{% if features.multiplayer_packets %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMPacketRemoteStatusAction> REMOTE_STATUS =
            REGISTERER.register("packet/remote_status", SFMPacketRemoteStatusAction::new);
{% endif %}

    private SFMPacketActions() {
    }

    public static void register(IEventBus bus) {
        REGISTERER.register(bus);
    }
}
