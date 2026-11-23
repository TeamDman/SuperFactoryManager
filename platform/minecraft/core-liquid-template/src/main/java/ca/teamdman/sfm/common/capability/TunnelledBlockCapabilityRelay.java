{% project_file_if targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.release_version_4_35_0 %}
package ca.teamdman.sfm.common.capability;

import ca.teamdman.sfm.common.event_bus.SFMSubscribeEvent;
import ca.teamdman.sfm.common.util.MCVersionDependentBehaviour;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.neoforged.neoforge.capabilities.ICapabilityInvalidationListener;
import net.neoforged.neoforge.event.level.LevelEvent;
{% case minecraft_version %}
{% when '1.20.3', '1.20.4' %}
import net.neoforged.neoforge.event.TickEvent;
{% else %}
import net.neoforged.neoforge.event.tick.LevelTickEvent;
{% endcase %}

import java.util.EnumMap;
import java.util.HashSet;
import java.util.IdentityHashMap;
import java.util.LinkedHashSet;
import java.util.Map;
import java.util.Set;

/**
 * Relays changes at the far provider to consumers watching the tunnel's position.
 * A provider's forwarded query does not forward NeoForge's position-scoped invalidations.
 * Listeners also watch absent providers, so an earlier cached null is invalidated on placement.
 */
@MCVersionDependentBehaviour // NeoForge position-scoped capabilities, 1.20.3+.
public final class TunnelledBlockCapabilityRelay {
    private static final Map<ServerLevel, Set<TunnelledBlockCapabilityRelay>> PENDING = new IdentityHashMap<>();

    private final BlockEntity tunnel;
    // NeoForge stores weak references; keep each listener alive with its tunnel.
    private final Map<Direction, ICapabilityInvalidationListener> listeners = new EnumMap<>(Direction.class);

    public TunnelledBlockCapabilityRelay(BlockEntity tunnel) {
        this.tunnel = tunnel;
    }

    /** Register once per exposed side, independently of which capability was queried. */
    public void watch(ServerLevel level, Direction side) {
        if (listeners.containsKey(side)) return;

        BlockPos farPos = tunnel.getBlockPos().relative(side.getOpposite());
        ICapabilityInvalidationListener listener = () -> {
            if (tunnel.isRemoved() || tunnel.getLevel() != level) {
                listeners.remove(side);
                return false;
            }
            // A callback must not query or invalidate the level; defer both to the tick hook.
            PENDING.computeIfAbsent(level, ignored -> new LinkedHashSet<>()).add(this);
            return true;
        };
        listeners.put(side, listener);
        level.registerCapabilityListener(farPos, listener);
    }

    @MCVersionDependentBehaviour
    @SFMSubscribeEvent
{% case minecraft_version %}
{% when '1.20.3', '1.20.4' %}
    public static void onLevelTick(TickEvent.LevelTickEvent event) {
        if (event.phase != TickEvent.Phase.END || !(event.level instanceof ServerLevel level)) return;
{% else %}
    public static void onLevelTick(LevelTickEvent.Post event) {
        if (!(event.getLevel() instanceof ServerLevel level)) return;
{% endcase %}
        flushPending(level);
    }

    private static void flushPending(ServerLevel level) {
        // Neighboring tunnels may notify each other. Each live position is visited once in a wave.
        Set<BlockPos> visited = new HashSet<>();
        Set<TunnelledBlockCapabilityRelay> batch;
        while ((batch = PENDING.remove(level)) != null) {
            for (TunnelledBlockCapabilityRelay relay : batch) {
                BlockEntity tunnel = relay.tunnel;
                BlockPos pos = tunnel.getBlockPos();
                if (tunnel.isRemoved() || tunnel.getLevel() != level) continue;
                if (!level.hasChunkAt(pos) || level.getBlockEntity(pos) != tunnel) continue;
                if (!visited.add(pos)) continue;
                level.invalidateCapabilities(pos);
            }
        }
    }

    @SFMSubscribeEvent
    public static void onLevelUnload(LevelEvent.Unload event) {
        if (event.getLevel() instanceof ServerLevel level) PENDING.remove(level);
    }
}
