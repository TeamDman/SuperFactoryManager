{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.workspace_panels or targets.mc_1_21_1 %}
{% project_file_if features.client_control_cli or features.explorer_compaction or features.explorer_navigation or features.explorer_search or features.file_explorer or features.java_symbols or features.registry_explorer or features.release_review or features.workspace_counterfactuals or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.explorer;

{% if features.client_theme or features.command_palette %}
import ca.teamdman.sfm.client.presentation.SFMItemIcon;
import ca.teamdman.sfm.client.presentation.SFMItemIconRenderer;
{% endif %}
import ca.teamdman.sfm.client.screen.SFMFontUtils;
{% if targets.mc_1_21_1 %}
import net.minecraft.client.gui.GuiGraphics;
{% else %}
import com.mojang.blaze3d.vertex.PoseStack;
{% endif %}
import net.minecraft.client.Minecraft;

import java.util.Objects;

/** Typed, render-ready presentation selected independently from resolver data. */
public record SFMExplorerPresentation(String label, Icon icon) {
    public SFMExplorerPresentation {
        label = Objects.requireNonNull(label, "label");
        if (label.isEmpty()) throw new IllegalArgumentException("Explorer presentation labels must not be empty");
        Objects.requireNonNull(icon, "icon");
    }

    /** A presentation icon knows how to draw itself without path-specific logic in the panel. */
{% if features.client_theme or features.command_palette %}
    public sealed interface Icon permits MarkerIcon, ItemIcon, DegradedIcon {
{% else %}
    public sealed interface Icon permits MarkerIcon, DegradedIcon {
{% endif %}
{% if targets.mc_1_21_1 %}
        void render(GuiGraphics poseStack, Minecraft minecraft, int x, int y, int height, int colour);
{% else %}
        void render(PoseStack poseStack, Minecraft minecraft, int x, int y, int height, int colour);
{% endif %}
    }

    /** The exclamation is an inspectable warning, not merely a colour distinction. */
    public record DegradedIcon(Icon baseline) implements Icon {
        public DegradedIcon { Objects.requireNonNull(baseline); }
{% if targets.mc_1_21_1 %}
        @Override public void render(GuiGraphics poseStack, Minecraft minecraft, int x, int y, int height, int colour) {
{% else %}
        @Override public void render(PoseStack poseStack, Minecraft minecraft, int x, int y, int height, int colour) {
{% endif %}
            baseline.render(poseStack,minecraft,x,y,height,colour);
            SFMFontUtils.draw(poseStack,minecraft.font,"!",x+11,y,0xFFFFFF55,true);
        }
    }

    /** Deterministic generic marker used when no richer contributor accepts an entry. */
    public record MarkerIcon(String marker) implements Icon {
        public MarkerIcon {
            marker = Objects.requireNonNull(marker, "marker");
            if (marker.isEmpty()) throw new IllegalArgumentException("Explorer marker icons must not be empty");
        }

        @Override
        public void render(
{% if targets.mc_1_21_1 %}
                GuiGraphics poseStack,
{% else %}
                PoseStack poseStack,
{% endif %}
                Minecraft minecraft,
                int x,
                int y,
                int height,
                int colour
        ) {
            int textY = y + Math.max(0, (height - minecraft.font.lineHeight) / 2);
            SFMFontUtils.draw(poseStack, minecraft.font, marker, x, textY, colour, true);
        }
    }

{% if features.client_theme or features.command_palette %}
    /** Minecraft ItemStack-backed icon contributed by the Minecraft presentation defaults. */
    public record ItemIcon(SFMItemIcon item) implements Icon {
        public ItemIcon {
            Objects.requireNonNull(item, "item");
        }

        @Override
        public void render(
{% if targets.mc_1_21_1 %}
                GuiGraphics poseStack,
{% else %}
                PoseStack poseStack,
{% endif %}
                Minecraft minecraft,
                int x,
                int y,
                int height,
                int colour
        ) {
            int iconY = y + Math.max(0, (height - SFMItemIconRenderer.SIZE) / 2);
            SFMItemIconRenderer.render(poseStack, minecraft, item, x, iconY);
        }
    }
{% endif %}
}
