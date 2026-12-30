package ca.teamdman.sfm.common.block.shape;

import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.shapes.VoxelShape;

{% if features.shape_cache_thread_safety_fix %}
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
{% else %}
import java.util.HashMap;
import java.util.Map;
{% endif %}
import java.util.function.Function;

public final class ShapeCache {
{% if features.shape_cache_thread_safety_fix %}
    private static final Map<BlockState, VoxelShape> STORAGE = new ConcurrentHashMap<>();
{% else %}
    private static final Map<BlockState, VoxelShape> STORAGE = new HashMap<>();
{% endif %}

    private ShapeCache() {
    }

    public static VoxelShape getOrCompute(BlockState state, Function<BlockState, VoxelShape> computeFunction) {
        return STORAGE.computeIfAbsent(state, computeFunction);
    }
}
