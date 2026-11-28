{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_119 %}
package ca.teamdman.sfm.client.net;

import ca.teamdman.sfm.common.net.ClientboundClientInboxValuePacket;
import ca.teamdman.sfm.common.net.SFMClientInboxAddress;
import ca.teamdman.sfm.common.registry.registration.SFMPackets;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.server.IntegratedServer;

import java.util.Optional;
{% if features.dev_119 %}
import ca.teamdman.sfm.client.program.ClientProgramIdentity;
{% endif %}

/** Client-thread network adapter; the inbox itself never opens a screen or owns input. */
public final class SFMClientInboxTransport {
    private SFMClientInboxTransport() {
    }

    public static Optional<SFMClientInboxRuntime.Subscription> subscribe(SFMClientInboxAddress address) {
{% if features.dev_119 %}
        return subscribe(address, Optional.empty());
    }

    public static Optional<SFMClientInboxRuntime.Subscription> subscribe(SFMClientInboxAddress address,
                                                                        Optional<ClientProgramIdentity> caller) {
{% endif %}
        observeCurrentWorld();
        if (!SFMClientPacketTransport.effectsAllowed(Minecraft.getInstance())) {
{% if features.dev_119 %}
            if (!SFMMultiplayerClientRuntime.available()) return Optional.empty();
            return SFMClientInboxRuntime.get().subscribe(address, caller, packet -> {
                if (!SFMMultiplayerClientRuntime.sendSubscription(packet.session(), address, caller, packet.subscribe())) {
                    throw new IllegalStateException("Remote inbox request was not accepted locally");
                }
            });
{% else %}
            return Optional.empty();
{% endif %}
        }
        return SFMClientInboxRuntime.get().subscribe(address, SFMPackets::sendToServer);
    }

    public static boolean receive(ClientboundClientInboxValuePacket packet) {
        if (!SFMClientPacketTransport.effectsAllowed(Minecraft.getInstance())) return false;
        observeCurrentWorld();
        return SFMClientInboxRuntime.get().receive(packet);
    }

    public static void observeCurrentWorld() {
        Minecraft minecraft = Minecraft.getInstance();
        IntegratedServer server = minecraft.getSingleplayerServer();
        LocalPlayer player = minecraft.player;
        SFMClientInboxRuntime.get().observeSessionIdentity(
{% if features.dev_119 %}
                SFMClientPacketTransport.effectsAllowed(minecraft) ? server : SFMMultiplayerClientRuntime.session().orElse(null),
{% else %}
                SFMClientPacketTransport.effectsAllowed(minecraft) ? server : null,
{% endif %}
                minecraft.level,
                player == null ? null : player.getUUID(),
                minecraft.level == null ? null : minecraft.level.dimension().location(),
{% if features.dev_119 %}
                SFMClientPacketTransport.effectsAllowed(minecraft) || SFMMultiplayerClientRuntime.available()
{% else %}
                SFMClientPacketTransport.effectsAllowed(minecraft)
{% endif %}
        );
    }
}
