{% project_file_if features.timeline_panels %}
package ca.teamdman.sfm.client.screen.workspace.timeline;

import ca.teamdman.sfm.client.screen.SFMFontUtils;
import ca.teamdman.sfm.client.screen.SFMGuiCrosshair;
import ca.teamdman.sfm.client.screen.workspace.SFMScreenPanelBounds;
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
import com.mojang.blaze3d.vertex.PoseStack;
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
import net.minecraft.client.gui.GuiGraphics;
{% when "26.1.2" %}
import net.minecraft.client.gui.GuiGraphicsExtractor;
{% endcase %}
import net.minecraft.ChatFormatting;
import net.minecraft.client.Minecraft;
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
import net.minecraft.client.gui.GuiComponent;
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
import net.minecraft.network.chat.Component;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;

import java.util.ArrayList;
import java.util.List;

/** Read-only fixture visualization. It is deliberately not backed by a Menu or player inventory. */
public final class SFMFalsifiedInventoryReplayPanel implements SFMSeekableTimelinePanel {
    public static final SFMTimelineBounds BOUNDS = SFMInventoryReplayFixture.BOUNDS;
    private static final int CHEST_SLOT = 2;
    private static final int PLAYER_SLOT = 13;
    private double keyframePosition;
    private SFMInventoryReplayState state = stateAt(0D);

    @Override
    public Component title() { return Component.literal("Falsified chest replay"); }

    @Override
    public Component narration() {
        return Component.literal("Inventory replay. ").append(Component.literal(state.phase()));
    }

    @Override
    public SFMTimelineBounds timelineBounds() { return BOUNDS; }

    @Override
    public SFMKeyframeTimeline animationTimeline(int ignored) { return SFMInventoryReplayFixture.TIMELINE; }

    @Override
    public void setTimelinePosition(int keyframe) { setTimelinePosition((double) keyframe); }

    @Override
    public void setTimelinePosition(double keyframePosition) {
        if (keyframePosition < BOUNDS.first() || keyframePosition > BOUNDS.last()) {
            throw new IllegalArgumentException("Inventory replay keyframe position is outside bounds: " + keyframePosition);
        }
        this.keyframePosition = keyframePosition;
        this.state = stateAt(keyframePosition);
    }

    public int timestep() { return (int) Math.round(keyframePosition); }
    public double keyframePosition() { return keyframePosition; }
    public SFMInventoryReplayState state() { return state; }

    @Override
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
    public void render(PoseStack poseStack, Minecraft minecraft, SFMScreenPanelBounds bounds, int mouseX, int mouseY,
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
    @ca.teamdman.sfm.common.util.MCVersionDependentBehaviour
    public void render(GuiGraphics graphics, Minecraft minecraft, SFMScreenPanelBounds bounds, int mouseX, int mouseY,
{% when "26.1.2" %}
    @ca.teamdman.sfm.common.util.MCVersionDependentBehaviour
    public void render(GuiGraphicsExtractor graphics, Minecraft minecraft, SFMScreenPanelBounds bounds, int mouseX, int mouseY,
{% endcase %}
                       float partialTick, boolean focused) {
        SFMInventoryReplayGeometry geometry = SFMInventoryReplayGeometry.fit(
                bounds.x(), bounds.y(), bounds.width(), bounds.height()
        );
        String heading = "Visual replay — no live inventory is modified";
        int headingX = bounds.x() + (bounds.width() - minecraft.font.width(heading)) / 2;
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
        SFMFontUtils.draw(poseStack, minecraft.font,
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
        SFMFontUtils.draw(graphics, minecraft.font,
{% endcase %}
                Component.literal(heading).withStyle(ChatFormatting.GOLD),
                headingX, bounds.y() + 8, 0xFFFFFFFF, false);

{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
        SFMFontUtils.draw(poseStack, minecraft.font, "Chest", geometry.left(), geometry.chestTop() - 11,
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
        SFMFontUtils.draw(graphics, minecraft.font, "Chest", geometry.left(), geometry.chestTop() - 11,
{% endcase %}
                0xFFDDDDDD, false);
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
        renderSlots(poseStack, minecraft, state.chestSlots(), geometry.left(), geometry.chestTop(),
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
        renderSlots(graphics, minecraft, state.chestSlots(), geometry.left(), geometry.chestTop(),
{% endcase %}
                geometry.slotPitch(), 9, 3, 0);

{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
        SFMFontUtils.draw(poseStack, minecraft.font, "Player inventory", geometry.left(),
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
        SFMFontUtils.draw(graphics, minecraft.font, "Player inventory", geometry.left(),
{% endcase %}
                geometry.playerMainTop() - 11, 0xFFDDDDDD, false);
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
        renderSlots(poseStack, minecraft, state.playerSlots(), geometry.left(), geometry.playerMainTop(),
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
        renderSlots(graphics, minecraft, state.playerSlots(), geometry.left(), geometry.playerMainTop(),
{% endcase %}
                geometry.slotPitch(), 9, 3, 0);
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
        renderSlots(poseStack, minecraft, state.playerSlots(), geometry.left(), geometry.hotbarTop(),
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
        renderSlots(graphics, minecraft, state.playerSlots(), geometry.left(), geometry.hotbarTop(),
{% endcase %}
                geometry.slotPitch(), 9, 1, 27);

        SFMInventoryReplayGeometry.Point source = geometry.chestSlotCenter(CHEST_SLOT);
        SFMInventoryReplayGeometry.Point destination = geometry.playerSlotCenter(PLAYER_SLOT);
        double progress = state.cursorPathPosition();
        int cursorX = (int) Math.round(source.x() + (destination.x() - source.x()) * progress);
        int cursorY = (int) Math.round(source.y() + (destination.y() - source.y()) * progress);
{% case minecraft_version %}
{% when "1.19.2" %}
        renderStack(minecraft, state.cursorStack(), cursorX - 8, cursorY - 8);
        poseStack.pushPose();
        poseStack.translate(0D, 0D, 250D);
        SFMGuiCrosshair.draw(poseStack, cursorX, cursorY, 7, 0xFF55FFFF);
        poseStack.popPose();
{% when "1.19.4" %}
        renderStack(poseStack, minecraft, state.cursorStack(), cursorX - 8, cursorY - 8);
        poseStack.pushPose();
        poseStack.translate(0D, 0D, 250D);
        SFMGuiCrosshair.draw(poseStack, cursorX, cursorY, 7, 0xFF55FFFF);
        poseStack.popPose();
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
        renderStack(graphics, minecraft, state.cursorStack(), cursorX - 8, cursorY - 8);
        graphics.pose().pushPose();
        graphics.pose().translate(0D, 0D, 250D);
        SFMGuiCrosshair.draw(graphics, cursorX, cursorY, 7, 0xFF55FFFF);
        graphics.pose().popPose();
{% when "26.1.2" %}
        renderStack(graphics, minecraft, state.cursorStack(), cursorX - 8, cursorY - 8);
        graphics.nextStratum();
        SFMGuiCrosshair.draw(graphics, cursorX, cursorY, 7, 0xFF55FFFF);
{% endcase %}

        String phase = String.format("keyframe %.2f  %s", keyframePosition, state.phase());
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
        SFMFontUtils.draw(poseStack, minecraft.font, phase,
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
        SFMFontUtils.draw(graphics, minecraft.font, phase,
{% endcase %}
                bounds.x() + Math.max(4, (bounds.width() - minecraft.font.width(phase)) / 2),
                bounds.y() + bounds.height() - 14, 0xFF55FFFF, false);
    }

    public static SFMInventoryReplayState stateAt(double keyframePosition) {
        if (keyframePosition < BOUNDS.first() || keyframePosition > BOUNDS.last()) {
            throw new IllegalArgumentException("Inventory replay keyframe position is outside bounds: " + keyframePosition);
        }
        List<ItemStack> chest = emptyStacks(27);
        List<ItemStack> player = emptyStacks(36);
        SFMInventoryReplayFixture.Frame frame = SFMInventoryReplayFixture.sample(keyframePosition);
        if (frame.chestOwnsCobblestone()) chest.set(CHEST_SLOT, new ItemStack(Items.COBBLESTONE));
        if (frame.playerOwnsCobblestone()) player.set(PLAYER_SLOT, new ItemStack(Items.COBBLESTONE));
        ItemStack cursor = frame.cursorOwnsCobblestone() ? new ItemStack(Items.COBBLESTONE) : ItemStack.EMPTY;
        return new SFMInventoryReplayState(chest, player, cursor, frame.cursorPathPosition(), frame.phase());
    }

    private static List<ItemStack> emptyStacks(int count) {
        List<ItemStack> result = new ArrayList<>(count);
        for (int i = 0; i < count; i++) result.add(ItemStack.EMPTY);
        return result;
    }

{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
    private static void renderSlots(PoseStack poseStack, Minecraft minecraft, List<ItemStack> stacks,
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
    @ca.teamdman.sfm.common.util.MCVersionDependentBehaviour
    private static void renderSlots(GuiGraphics graphics, Minecraft minecraft, List<ItemStack> stacks,
{% when "26.1.2" %}
    @ca.teamdman.sfm.common.util.MCVersionDependentBehaviour
    private static void renderSlots(GuiGraphicsExtractor graphics, Minecraft minecraft, List<ItemStack> stacks,
{% endcase %}
                                    int left, int top, int slotSize, int columns, int rows, int stackOffset) {
        for (int index = 0; index < columns * rows; index++) {
            int x = left + index % columns * slotSize;
            int y = top + index / columns * slotSize;
{% case minecraft_version %}
{% when "1.19.2" %}
            GuiComponent.fill(poseStack, x, y, x + slotSize - 1, y + slotSize - 1, 0xFF8B8B8B);
            GuiComponent.fill(poseStack, x + 1, y + 1, x + slotSize - 2, y + slotSize - 2, 0xFF373737);
            renderStack(minecraft, stacks.get(stackOffset + index), x + (slotSize - 16) / 2,
{% when "1.19.4" %}
            GuiComponent.fill(poseStack, x, y, x + slotSize - 1, y + slotSize - 1, 0xFF8B8B8B);
            GuiComponent.fill(poseStack, x + 1, y + 1, x + slotSize - 2, y + slotSize - 2, 0xFF373737);
            renderStack(poseStack, minecraft, stacks.get(stackOffset + index), x + (slotSize - 16) / 2,
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
            graphics.fill(x, y, x + slotSize - 1, y + slotSize - 1, 0xFF8B8B8B);
            graphics.fill(x + 1, y + 1, x + slotSize - 2, y + slotSize - 2, 0xFF373737);
            renderStack(graphics, minecraft, stacks.get(stackOffset + index), x + (slotSize - 16) / 2,
{% endcase %}
                    y + (slotSize - 16) / 2);
        }
    }

{% case minecraft_version %}
{% when "1.19.2" %}
    private static void renderStack(Minecraft minecraft, ItemStack stack, int x, int y) {
{% when "1.19.4" %}
    @ca.teamdman.sfm.common.util.MCVersionDependentBehaviour
    private static void renderStack(PoseStack poseStack, Minecraft minecraft, ItemStack stack, int x, int y) {
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
    @ca.teamdman.sfm.common.util.MCVersionDependentBehaviour
    private static void renderStack(GuiGraphics graphics, Minecraft minecraft, ItemStack stack, int x, int y) {
{% when "26.1.2" %}
    @ca.teamdman.sfm.common.util.MCVersionDependentBehaviour
    private static void renderStack(GuiGraphicsExtractor graphics, Minecraft minecraft, ItemStack stack, int x, int y) {
{% endcase %}
        if (stack.isEmpty()) return;
{% case minecraft_version %}
{% when "1.19.2" %}
        minecraft.getItemRenderer().renderAndDecorateItem(stack, x, y);
        minecraft.getItemRenderer().renderGuiItemDecorations(minecraft.font, stack, x, y);
{% when "1.19.4" %}
        minecraft.getItemRenderer().renderAndDecorateItem(poseStack, stack, x, y);
        minecraft.getItemRenderer().renderGuiItemDecorations(poseStack, minecraft.font, stack, x, y);
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
        graphics.renderItem(stack, x, y);
        graphics.renderItemDecorations(minecraft.font, stack, x, y);
{% when "26.1.2" %}
        graphics.item(stack, x, y);
        graphics.itemDecorations(minecraft.font, stack, x, y);
{% endcase %}
    }
}
