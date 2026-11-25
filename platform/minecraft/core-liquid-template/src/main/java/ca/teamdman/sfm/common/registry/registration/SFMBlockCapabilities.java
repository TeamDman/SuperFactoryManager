{% project_file_if targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_path_if targets.mc_1_20_3 or targets.mc_1_20_4 'src/main/java/ca/teamdman/sfm/common/registry/SFMBlockCapabilities.java' %}
{% if targets.mc_1_20_3 or targets.mc_1_20_4 %}
package ca.teamdman.sfm.common.registry;
{% else %}
package ca.teamdman.sfm.common.registry.registration;
{% endif %}

import ca.teamdman.sfm.common.capability.BufferBlockCapabilityProvider;
{% if features.tunnelled_capability_invalidation %}
import ca.teamdman.sfm.common.capability.TunnelledBlockCapabilityRelayOwner;
{% endif %}
{% if targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 %}
import ca.teamdman.sfm.common.capability.CauldronBlockCapabilityProvider;
{% endif %}
import ca.teamdman.sfm.common.capability.SFMBlockCapabilityKind;
import ca.teamdman.sfm.common.capability.SFMWellKnownCapabilities;
import ca.teamdman.sfm.common.event_bus.SFMSubscribeEvent;
{% if targets.mc_1_20_3 or targets.mc_1_20_4 %}
import ca.teamdman.sfm.common.registry.registration.SFMBlockEntities;
import ca.teamdman.sfm.common.registry.registration.SFMBlocks;
import ca.teamdman.sfm.common.registry.registration.SFMResourceTypes;
{% else %}
import ca.teamdman.sfm.common.registry.SFMRegistryObject;
{% endif %}
import ca.teamdman.sfm.common.resourcetype.ResourceType;
import ca.teamdman.sfm.common.util.MCVersionDependentBehaviour;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
{% if features.tunnelled_capability_invalidation %}
import net.minecraft.server.level.ServerLevel;
{% endif %}
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
{% if targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 %}
import net.minecraft.world.level.block.Blocks;
{% endif %}
import net.minecraft.world.level.block.entity.BarrelBlockEntity;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.neoforged.neoforge.capabilities.BlockCapability;
import net.neoforged.neoforge.capabilities.Capabilities;
import net.neoforged.neoforge.capabilities.IBlockCapabilityProvider;
import net.neoforged.neoforge.capabilities.RegisterCapabilitiesEvent;
{% if targets.mc_26_1_2 %}
import net.neoforged.neoforge.transfer.ResourceHandler;
import net.neoforged.neoforge.transfer.item.ItemResource;
import net.neoforged.neoforge.transfer.item.VanillaContainerWrapper;
{% else %}
import net.neoforged.neoforge.items.IItemHandler;
import net.neoforged.neoforge.items.wrapper.InvWrapper;
{% endif %}
import org.jetbrains.annotations.Nullable;

import java.util.List;

@MCVersionDependentBehaviour // 1.20.3+
public class SFMBlockCapabilities {

    @SuppressWarnings("Convert2Lambda")
    @SFMSubscribeEvent
    private static void registerCapabilities(RegisterCapabilitiesEvent event) {

        event.registerBlockEntity(
{% if targets.mc_26_1_2 %}
                Capabilities.Item.BLOCK,
{% else %}
                Capabilities.ItemHandler.BLOCK,
{% endif %}
                SFMBlockEntities.PRINTING_PRESS.get(),
                (blockEntity, direction) -> blockEntity.INVENTORY
        );

        event.registerBlockEntity(
{% if targets.mc_26_1_2 %}
                Capabilities.Fluid.BLOCK,
{% else %}
                Capabilities.FluidHandler.BLOCK,
{% endif %}
                SFMBlockEntities.WATER_TANK.get(),
                (blockEntity, direction) -> blockEntity.TANK
        );

        event.registerBlock(
{% if targets.mc_26_1_2 %}
                Capabilities.Item.BLOCK,
{% else %}
                Capabilities.ItemHandler.BLOCK,
{% endif %}
                new IBlockCapabilityProvider<>() {
                    @Override
{% if targets.mc_26_1_2 %}
                    public @Nullable ResourceHandler<ItemResource> getCapability(
{% else %}
                    public @Nullable IItemHandler getCapability(
{% endif %}
                            Level level,
                            BlockPos pos,
                            BlockState state,
                            @Nullable BlockEntity blockEntity,
                            Direction context
                    ) {

                        if (blockEntity instanceof BarrelBlockEntity bbe) {
{% if targets.mc_26_1_2 %}
                            return VanillaContainerWrapper.of(bbe);
{% else %}
                            return new InvWrapper(bbe);
                        }
                        return null;
                    }
                },
                SFMBlocks.TEST_BARREL.get()
        );

        event.registerBlock(
                Capabilities.ItemHandler.BLOCK,
                new IBlockCapabilityProvider<>() {
                    @Override
                    public @Nullable IItemHandler getCapability(
                            Level level,
                            BlockPos pos,
                            BlockState state,
                            @Nullable BlockEntity blockEntity,
                            Direction context
                    ) {

                        if (blockEntity instanceof BarrelBlockEntity bbe) {
                            return new InvWrapper(bbe);
{% endif %}
                        }
                        return null;
                    }
                },
                SFMBlocks.TEST_BARREL.get()
        );

        event.registerBlockEntity(
{% if targets.mc_26_1_2 %}
                Capabilities.Fluid.BLOCK,
{% else %}
                Capabilities.FluidHandler.BLOCK,
{% endif %}
                SFMBlockEntities.TEST_BARREL_TANK.get(),
                (blockEntity, direction) -> blockEntity.getTank()
        );

{% if targets.mc_26_1_2 %}
/*        event.registerBlock(
                Capabilities.Fluid.BLOCK,
{% else %}
        event.registerBlock(
                Capabilities.FluidHandler.BLOCK,
{% endif %}
                new CauldronBlockCapabilityProvider(),
                Blocks.CAULDRON,
                Blocks.LAVA_CAULDRON,
                Blocks.WATER_CAULDRON
{% if targets.mc_26_1_2 %}
        );*/
{% else %}
        );
{% endif %}

        event.registerBlockEntity(
                SFMWellKnownCapabilities.ITEM_HANDLER.capabilityKind(),
                SFMBlockEntities.MANAGER.get(),
                (manager, direction) -> manager.invWrapper
        );

        SFMResourceTypes.registry().values().forEach(resourceType -> {
            registerCapabilitiesForResourceType(event, resourceType);
        });

    }

    private static <STACK, ITEM, CAP> void registerCapabilitiesForResourceType(
            RegisterCapabilitiesEvent event,
            ResourceType<STACK, ITEM, CAP> resourceType
    ) {

        BlockCapability<CAP, @Nullable Direction> resourceTypeBlockCapability = resourceType
                .capabilityKind()
                .capabilityKind();

        IBlockCapabilityProvider<CAP, @Nullable Direction> capabilityProxy = createCapabilityProxy(
                resourceTypeBlockCapability);

        for (SFMRegistryObject<Block, ?> tunnelledBlock : List.of(
                SFMBlocks.TUNNELLED_MANAGER,
                SFMBlocks.TUNNELLED_CABLE,
                SFMBlocks.TUNNELLED_CABLE_FACADE,
                SFMBlocks.TUNNELLED_FANCY_CABLE,
                SFMBlocks.TUNNELLED_FANCY_CABLE_FACADE
        )) {

            event.registerBlock(
                    resourceTypeBlockCapability,
                    capabilityProxy,
                    tunnelledBlock.get()
            );
        }

        BufferBlockCapabilityProvider bufferCapabilityProvider = new BufferBlockCapabilityProvider();
        @SuppressWarnings({"unchecked", "rawtypes"})
        IBlockCapabilityProvider<?, @Nullable Direction> providerForKind = bufferCapabilityProvider
                .specialize((SFMBlockCapabilityKind) resourceType.capabilityKind());

        event.registerBlockEntity(
                resourceTypeBlockCapability,
                SFMBlockEntities.BUFFER.get(),
                (blockEntity, direction) -> {
                    //noinspection unchecked
                    return (CAP) providerForKind.getCapability(
                            blockEntity.getLevel(),
                            blockEntity.getBlockPos(),
                            blockEntity.getBlockState(),
                            blockEntity,
                            direction
                    );
                }
        );
    }

    @SuppressWarnings("Convert2Lambda")
    private static <T> IBlockCapabilityProvider<T, @Nullable Direction> createCapabilityProxy(BlockCapability<?, @Nullable Direction> cap) {

        return new IBlockCapabilityProvider<>() {
            @Override
            public @Nullable T getCapability(
                    Level level,
                    BlockPos blockPos,
                    BlockState blockState,
                    @Nullable BlockEntity blockEntity,
                    @Nullable Direction side
            ) {

                if (side == null) return null;
{% if features.tunnelled_capability_invalidation %}
                if (level instanceof ServerLevel serverLevel
                        && blockEntity instanceof TunnelledBlockCapabilityRelayOwner owner) {
                    owner.sfm$getCapabilityRelay().watch(serverLevel, side);
                }
{% endif %}
                var offset = blockPos.relative(side.getOpposite());
                //noinspection unchecked
                return (T) level.getCapability(cap, offset, side);
            }
        };
    }

}
