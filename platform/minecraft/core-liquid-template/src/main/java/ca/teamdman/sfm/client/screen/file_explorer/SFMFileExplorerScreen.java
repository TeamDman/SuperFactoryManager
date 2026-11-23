{% project_file_if features.file_explorer or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.legacy_file_explorer or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.workspace_panels %}
package ca.teamdman.sfm.client.screen.file_explorer;

import ca.teamdman.sfm.client.screen.workspace.SFMScreenPanelBounds;
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspacePanelContext;
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspacePanelId;
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
import com.mojang.blaze3d.vertex.PoseStack;
{% when "26.1.2" %}
import net.minecraft.client.gui.GuiGraphicsExtractor;
{% else %}
import net.minecraft.client.gui.GuiGraphics;
{% endcase %}
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;
import org.jetbrains.annotations.Nullable;

import java.nio.file.Path;
import java.util.List;
import java.util.function.Consumer;

/** Compatibility full-screen wrapper around the composable explorer panel. */
public class SFMFileExplorerScreen extends Screen {
    private final @Nullable Screen previousScreen;
    private final SFMFileExplorerPanel panel;
    private boolean opened;

    public SFMFileExplorerScreen(
            @Nullable Screen previousScreen,
            SFMFileExplorerSource source,
            Consumer<SFMFileExplorerModel.OpenIntent> openIntentConsumer
    ) {
        super(Component.literal("SFM File Explorer"));
        this.previousScreen = previousScreen;
        this.panel = new SFMFileExplorerPanel(source, openIntentConsumer);
    }

    public static SFMFileExplorerScreen createFixture(@Nullable Screen previousScreen) {
        return new SFMFileExplorerScreen(previousScreen, new SFMFileExplorerFixtureSource(), intent -> {});
    }

    public SFMFileExplorerPanel panel() { return panel; }

    public void acceptSnapshot(SFMFileExplorerSnapshot snapshot) { panel.acceptSnapshot(snapshot); }

    @Override
    public boolean isPauseScreen() { return false; }

    @Override
    protected void init() {
        super.init();
        SFMScreenPanelBounds bounds = new SFMScreenPanelBounds(0, 0, width, height);
        if (opened) panel.resized(minecraft, bounds);
        else {
            opened = true;
            panel.opened(minecraft, bounds, SFMWorkspacePanelContext.unhosted(new SFMWorkspacePanelId(0)));
        }
    }

    @Override
    public void onClose() {
        closePanel();
        Minecraft.getInstance().setScreen(previousScreen);
    }

    @Override
    public void removed() {
        closePanel();
        super.removed();
    }

    private void closePanel() {
        if (!opened) return;
        opened = false;
        panel.closed();
    }

    @Override
    public Component getNarrationMessage() { return panel.narration(); }

    @Override
{% case minecraft_version %}
{% when "26.1.2" %}
    public boolean keyPressed(net.minecraft.client.input.KeyEvent event) {
        int keyCode = event.key();
        int scanCode = event.scancode();
        int modifiers = event.modifiers();
        return panel.keyPressed(keyCode, scanCode, modifiers) || super.keyPressed(event);
    }
{% else %}
    public boolean keyPressed(int keyCode, int scanCode, int modifiers) {
        return panel.keyPressed(keyCode, scanCode, modifiers) || super.keyPressed(keyCode, scanCode, modifiers);
    }
{% endcase %}

    @Override
{% case minecraft_version %}
{% when "26.1.2" %}
    public boolean mouseClicked(net.minecraft.client.input.MouseButtonEvent event, boolean doubleClick) {
        double mouseX = event.x();
        double mouseY = event.y();
        int button = event.button();
        return panel.mouseClicked(mouseX, mouseY, button) || super.mouseClicked(event, doubleClick);
    }
{% else %}
    public boolean mouseClicked(double mouseX, double mouseY, int button) {
        return panel.mouseClicked(mouseX, mouseY, button) || super.mouseClicked(mouseX, mouseY, button);
    }
{% endcase %}

{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1" %}
    @Override
    public boolean mouseScrolled(double mouseX, double mouseY, double delta) {
        return panel.mouseScrolled(mouseX, mouseY, delta) || super.mouseScrolled(mouseX, mouseY, delta);
    }
{% else %}
    @Override
    @ca.teamdman.sfm.common.util.MCVersionDependentBehaviour
    public boolean mouseScrolled(double mouseX, double mouseY, double horizontalDelta, double delta) {
        return panel.mouseScrolled(mouseX, mouseY, delta) || super.mouseScrolled(mouseX, mouseY, horizontalDelta, delta);
    }
{% endcase %}

    @Override
    public void onFilesDrop(List<Path> paths) { panel.onFilesDrop(List.copyOf(paths)); }

{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
    @Override
    public void render(PoseStack poseStack, int mouseX, int mouseY, float partialTick) {
        renderBackground(poseStack);
        panel.render(poseStack, minecraft, new SFMScreenPanelBounds(0, 0, width, height),
                mouseX, mouseY, partialTick, true);
        super.render(poseStack, mouseX, mouseY, partialTick);
    }
{% when "1.20", "1.20.1" %}
    @Override
    @ca.teamdman.sfm.common.util.MCVersionDependentBehaviour
    public void render(GuiGraphics graphics, int mouseX, int mouseY, float partialTick) {
        renderBackground(graphics);
        panel.render(graphics, minecraft, new SFMScreenPanelBounds(0, 0, width, height),
                mouseX, mouseY, partialTick, true);
        super.render(graphics, mouseX, mouseY, partialTick);
    }
{% when "26.1.2" %}
    @Override
    @ca.teamdman.sfm.common.util.MCVersionDependentBehaviour
    public void extractRenderState(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float partialTick) {
        panel.render(graphics, minecraft, new SFMScreenPanelBounds(0, 0, width, height),
                mouseX, mouseY, partialTick, true);
        super.extractRenderState(graphics, mouseX, mouseY, partialTick);
    }
{% else %}
    @Override
    @ca.teamdman.sfm.common.util.MCVersionDependentBehaviour
    public void render(GuiGraphics graphics, int mouseX, int mouseY, float partialTick) {
        renderBackground(graphics, mouseX, mouseY, partialTick);
        panel.render(graphics, minecraft, new SFMScreenPanelBounds(0, 0, width, height),
                mouseX, mouseY, partialTick, true);
        super.render(graphics, mouseX, mouseY, partialTick);
    }
{% endcase %}
}
