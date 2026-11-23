{% project_file_unless targets.mc_26_1_2 %}
{% project_file_path_if targets.mc_1_20_2 or targets.mc_1_20_3 'src/main/java/ca/teamdman/sfm/common/resourcetype/exclude/SlurryResourceType.java' %}
{% if targets.mc_1_20_2 or targets.mc_1_20_3 %}
package ca.teamdman.sfm.common.resourcetype.exclude;
{% else %}
package ca.teamdman.sfm.common.resourcetype;
{% endif %}

import ca.teamdman.sfm.common.block.BufferBlock;
import ca.teamdman.sfm.common.blockentity.BufferBlockEntityContents;
import ca.teamdman.sfm.common.capability.SFMBlockCapabilityKind;
import ca.teamdman.sfm.common.compat.SFMMekanismCompat;
import ca.teamdman.sfm.common.registry.SFMRegistryWrapper;
import mekanism.api.Action;
import mekanism.api.MekanismAPI;
import mekanism.api.chemical.ChemicalTankBuilder;
import mekanism.api.chemical.slurry.ISlurryHandler;
import mekanism.api.chemical.slurry.Slurry;
import mekanism.api.chemical.slurry.SlurryStack;
{% if targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 %}
import mekanism.common.capabilities.Capabilities;
{% endif %}
import mekanism.common.lib.transmitter.TransmissionType;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.tags.TagKey;
{% if targets.mc_1_20_2 or targets.mc_1_20_3 %}
import net.neoforged.neoforge.common.capabilities.CapabilityManager;
import net.neoforged.neoforge.common.capabilities.CapabilityToken;

{% elsif targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_20 or targets.mc_1_20_1 %}
import net.minecraftforge.common.capabilities.CapabilityManager;
import net.minecraftforge.common.capabilities.CapabilityToken;
{% endif %}
import java.util.stream.Stream;

public class SlurryResourceType extends RegistryBackedResourceType<SlurryStack, Slurry, ISlurryHandler> {
    public static final SFMBlockCapabilityKind<ISlurryHandler> CAP = new SFMBlockCapabilityKind<>(
{% if targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 %}
            Capabilities.SLURRY.block()
{% else %}
            CapabilityManager.get(new CapabilityToken<>() {
            })
{% endif %}
    );

    public SlurryResourceType() {
        super(CAP);
    }

    @Override
    public ISlurryHandler createHandlerForBufferBlock(BufferBlockEntityContents contents) {
        return (ChemicalTankBuilder.BasicSlurryTank) ChemicalTankBuilder.SLURRY.create(
                Long.MAX_VALUE,
                extracting -> {
                    ResourceType<?, ?, ?> resourceType = SFMMekanismCompat.getResourceType(TransmissionType.SLURRY);
                    boolean isValid = resourceType != null && contents.allowInsertion(resourceType);
                    if (isValid) {
                        contents.lastUsedResource = BufferBlock.ContainedResource.Chemical;
                    }
                    return isValid;
                },
                null
        );
    }

    @Override
    public long getAmount(SlurryStack stack) {
        return stack.getAmount();
    }

    @Override
    public SlurryStack getStackInSlot(
            ISlurryHandler handler,
            int slot
    ) {
        return handler.getChemicalInTank(slot);
    }

    @Override
    public SlurryStack extract(
            ISlurryHandler handler,
            int slot,
            long amount,
            boolean simulate
    ) {
        return handler.extractChemical(slot, amount, simulate ? Action.SIMULATE : Action.EXECUTE);
    }

    @Override
    public int getSlots(ISlurryHandler handler) {
        return handler.getTanks();
    }

    @Override
    public long getMaxStackSize(SlurryStack stack) {
        return Long.MAX_VALUE;
    }

    @Override
    public long getMaxStackSizeForSlot(
            ISlurryHandler handler,
            int slot
    ) {
        return handler.getTankCapacity(slot);
    }

    @Override
    public SlurryStack insert(
            ISlurryHandler handler,
            int slot,
            SlurryStack stack,
            boolean simulate
    ) {
        return handler.insertChemical(slot, stack, simulate ? Action.SIMULATE : Action.EXECUTE);
    }

    @Override
    public boolean isEmpty(SlurryStack stack) {
        return stack.isEmpty();
    }

    @Override
    public SlurryStack getEmptyStack() {
        return SlurryStack.EMPTY;
    }

    @Override
    public boolean matchesStackType(Object o) {
        return o instanceof SlurryStack;
    }

    @Override
    public boolean matchesCapabilityHandler(Object o) {
        return o instanceof ISlurryHandler;
    }

    @Override
    public Stream<ResourceLocation> getTagsForStack(SlurryStack slurryStack) {
{% if targets.mc_1_21_0 or targets.mc_1_21_1 %}
        return slurryStack.getChemical().getTags().map(TagKey::location);
{% else %}
        return slurryStack.getType().getTags().map(TagKey::location);
{% endif %}
    }

    @Override
    public SFMRegistryWrapper<Slurry> getRegistry() {
{% if targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 %}
        return new SFMRegistryWrapper<>(MekanismAPI.SLURRY_REGISTRY);
{% else %}
        return new SFMRegistryWrapper<>(MekanismAPI.slurryRegistry());
{% endif %}
    }

    @Override
    public Slurry getItem(SlurryStack stack) {
{% if targets.mc_1_21_0 or targets.mc_1_21_1 %}
        return stack.getChemical();
{% else %}
        return stack.getType();
{% endif %}
    }

    @Override
    public SlurryStack copy(SlurryStack stack) {
        return stack.copy();
    }

    @Override
    protected SlurryStack setCount(
            SlurryStack stack,
            long amount
    ) {
        stack.setAmount(amount);
        return stack;
    }
}
