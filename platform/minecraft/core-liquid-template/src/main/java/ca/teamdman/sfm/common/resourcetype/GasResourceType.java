{% project_file_unless targets.mc_26_1_2 %}
{% project_file_path_if targets.mc_1_20_2 or targets.mc_1_20_3 'src/main/java/ca/teamdman/sfm/common/resourcetype/exclude/GasResourceType.java' %}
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
import mekanism.api.chemical.gas.Gas;
import mekanism.api.chemical.gas.GasStack;
import mekanism.api.chemical.gas.IGasHandler;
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

public class GasResourceType extends RegistryBackedResourceType<GasStack, Gas, IGasHandler> {
    public static final SFMBlockCapabilityKind<IGasHandler> CAP = new SFMBlockCapabilityKind<>(
{% if targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 %}
            Capabilities.GAS.block()
{% else %}
            CapabilityManager.get(new CapabilityToken<>() {
            })
{% endif %}
    );


    public GasResourceType() {
        super(CAP);
    }

    @Override
    public IGasHandler createHandlerForBufferBlock(BufferBlockEntityContents contents) {
        return (ChemicalTankBuilder.BasicGasTank) ChemicalTankBuilder.GAS.create(
                contents.tier.getIntScalarMaxStackSize(),
                extracting -> {
                    ResourceType<?, ?, ?> resourceType = SFMMekanismCompat.getResourceType(TransmissionType.GAS);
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
    public long getAmount(GasStack gasStack) {
        return gasStack.getAmount();
    }

    @Override
    public GasStack getStackInSlot(
            IGasHandler iGasHandler,
            int slot
    ) {
        return iGasHandler.getChemicalInTank(slot);
    }

    @Override
    public Stream<ResourceLocation> getTagsForStack(GasStack gasStack) {
{% if targets.mc_1_21_0 or targets.mc_1_21_1 %}
        return gasStack.getChemical().getTags().map(TagKey::location);
{% else %}
        return gasStack.getType().getTags().map(TagKey::location);
{% endif %}
    }

    @Override
    public GasStack extract(
            IGasHandler handler,
            int slot,
            long amount,
            boolean simulate
    ) {
        return handler.extractChemical(slot, amount, simulate ? Action.SIMULATE : Action.EXECUTE);
    }

    @Override
    public int getSlots(IGasHandler handler) {
        return handler.getTanks();
    }

    @Override
    public long getMaxStackSize(GasStack gasStack) {
        return Long.MAX_VALUE;
    }

    @Override
    public long getMaxStackSizeForSlot(
            IGasHandler handler,
            int slot
    ) {
        return handler.getTankCapacity(slot);
    }

    @Override
    public GasStack insert(
            IGasHandler handler,
            int slot,
            GasStack gasStack,
            boolean simulate
    ) {
        return handler.insertChemical(slot, gasStack, simulate ? Action.SIMULATE : Action.EXECUTE);
    }

    @Override
    public boolean isEmpty(GasStack gasStack) {
        return gasStack.isEmpty();
    }

    @Override
    public GasStack getEmptyStack() {
        return GasStack.EMPTY;
    }

    @Override
    public boolean matchesStackType(Object o) {
        return o instanceof GasStack;
    }

    @Override
    public boolean matchesCapabilityHandler(Object o) {
        return o instanceof IGasHandler;
    }


    @Override
    public SFMRegistryWrapper<Gas> getRegistry() {
{% if targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 %}
        return new SFMRegistryWrapper<>(MekanismAPI.GAS_REGISTRY);
{% else %}
        return new SFMRegistryWrapper<>(MekanismAPI.gasRegistry());
{% endif %}
    }

    @Override
    public Gas getItem(GasStack gasStack) {
{% if targets.mc_1_21_0 or targets.mc_1_21_1 %}
        return gasStack.getChemical();
{% else %}
        return gasStack.getType();
{% endif %}
    }

    @Override
    public GasStack copy(GasStack gasStack) {
        return gasStack.copy();
    }

    @Override
    protected GasStack setCount(
            GasStack gasStack,
            long amount
    ) {
        gasStack.setAmount(amount);
        return gasStack;
    }
}
