{% project_file_unless targets.mc_26_1_2 %}
{% project_file_path_if targets.mc_1_20_2 or targets.mc_1_20_3 'src/main/java/ca/teamdman/sfm/common/resourcetype/exclude/PigmentResourceType.java' %}
{% if targets.mc_1_20_2 or targets.mc_1_20_3 %}
{% line_endings crlf %}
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
import mekanism.api.chemical.pigment.IPigmentHandler;
import mekanism.api.chemical.pigment.Pigment;
import mekanism.api.chemical.pigment.PigmentStack;
{% if targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 %}
import mekanism.common.capabilities.Capabilities;
{% endif %}
import mekanism.common.lib.transmitter.TransmissionType;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.tags.TagKey;
{% if targets.mc_1_20_2 %}
import net.minecraftforge.common.capabilities.CapabilityManager;
import net.minecraftforge.common.capabilities.CapabilityToken;

{% elsif targets.mc_1_20_3 %}
import net.neoforged.neoforge.common.capabilities.CapabilityManager;
import net.neoforged.neoforge.common.capabilities.CapabilityToken;

{% elsif targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_20 or targets.mc_1_20_1 %}
import net.minecraftforge.common.capabilities.CapabilityManager;
import net.minecraftforge.common.capabilities.CapabilityToken;
{% endif %}
import java.util.stream.Stream;

public class PigmentResourceType extends RegistryBackedResourceType<PigmentStack, Pigment, IPigmentHandler> {
    public static final SFMBlockCapabilityKind<IPigmentHandler> CAP = new SFMBlockCapabilityKind<>(
{% if targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 %}
            Capabilities.PIGMENT.block()
{% else %}
            CapabilityManager.get(new CapabilityToken<>() {
            })
{% endif %}
    );

    public PigmentResourceType() {
        super(CAP);
    }

    @Override
    public IPigmentHandler createHandlerForBufferBlock(BufferBlockEntityContents contents) {
        return (ChemicalTankBuilder.BasicPigmentTank) ChemicalTankBuilder.PIGMENT.create(
                contents.tier.getLongScalarMaxStackSize(),
                extracting -> {
                    ResourceType<?, ?, ?> resourceType = SFMMekanismCompat.getResourceType(TransmissionType.PIGMENT);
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
    public long getAmount(PigmentStack stack) {
        return stack.getAmount();
    }

    @Override
    public PigmentStack getStackInSlot(
            IPigmentHandler handler,
            int slot
    ) {
        return handler.getChemicalInTank(slot);
    }

    @Override
    public PigmentStack extract(
            IPigmentHandler handler,
            int slot,
            long amount,
            boolean simulate
    ) {
        return handler.extractChemical(slot, amount, simulate ? Action.SIMULATE : Action.EXECUTE);
    }

    @Override
    public int getSlots(IPigmentHandler handler) {
        return handler.getTanks();
    }

    @Override
    public long getMaxStackSize(PigmentStack stack) {
        return Long.MAX_VALUE;
    }

    @Override
    public long getMaxStackSizeForSlot(
            IPigmentHandler handler,
            int slot
    ) {
        return handler.getTankCapacity(slot);
    }

    @Override
    public PigmentStack insert(
            IPigmentHandler handler,
            int slot,
            PigmentStack stack,
            boolean simulate
    ) {
        return handler.insertChemical(slot, stack, simulate ? Action.SIMULATE : Action.EXECUTE);
    }

    @Override
    public boolean isEmpty(PigmentStack stack) {
        return stack.isEmpty();
    }

    @Override
    public PigmentStack getEmptyStack() {
        return PigmentStack.EMPTY;
    }

    @Override
    public boolean matchesStackType(Object o) {
        return o instanceof PigmentStack;
    }

    @Override
    public boolean matchesCapabilityHandler(Object o) {
        return o instanceof IPigmentHandler;
    }

    @Override
    public Stream<ResourceLocation> getTagsForStack(PigmentStack pigmentStack) {
{% if targets.mc_1_21_0 or targets.mc_1_21_1 %}
        return pigmentStack.getChemical().getTags().map(TagKey::location);
{% else %}
        return pigmentStack.getType().getTags().map(TagKey::location);
{% endif %}
    }


    @Override
    public SFMRegistryWrapper<Pigment> getRegistry() {
{% if targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 %}
        return new SFMRegistryWrapper<>(MekanismAPI.PIGMENT_REGISTRY);
{% else %}
        return new SFMRegistryWrapper<>(MekanismAPI.pigmentRegistry());
{% endif %}
    }

    @Override
    public Pigment getItem(PigmentStack stack) {
{% if targets.mc_1_21_0 or targets.mc_1_21_1 %}
        return stack.getChemical();
{% else %}
        return stack.getType();
{% endif %}
    }

    @Override
    public PigmentStack copy(PigmentStack stack) {
        return stack.copy();
    }

    @Override
    protected PigmentStack setCount(
            PigmentStack stack,
            long amount
    ) {
        stack.setAmount(amount);
        return stack;
    }
}
