package ca.teamdman.sfm.common.program;

import ca.teamdman.sfm.common.resourcetype.ResourceType;
import ca.teamdman.sfml.ast.Label;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
{% if features.dev_119 %}
import org.jetbrains.annotations.Nullable;
{% else %}
{% endif %}

public interface LimitedSlot<STACK, ITEM, CAP> {
    ResourceType<STACK, ITEM, CAP> getType();

    CAP getHandler();

{% if features.dev_119 %}
    @Nullable BlockPos getPos();
{% else %}
    BlockPos getPos();
{% endif %}

{% if features.dev_119 %}
    @Nullable Label getLabel();
{% else %}
    Label getLabel();
{% endif %}

{% if features.dev_119 %}
    @Nullable Direction getDirection();
{% else %}
    Direction getDirection();
{% endif %}

    int getSlot();
}
