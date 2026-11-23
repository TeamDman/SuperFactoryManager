{% project_file_if features.game_puppet_runtime and features.item_picker %}
{% project_file_if features.workspace_panel_lookup or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.workspace_panels %}
package ca.teamdman.sfm.gametest.puppet.action;

{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4" %}
{% when "1.21", "1.21.1", "26.1.2" %}
import ca.teamdman.sfm.common.util.SFMResourceLocation;

{% endcase %}
import ca.teamdman.sfm.client.screen.item_picker.SFMItemPickerPanel;
import ca.teamdman.sfm.client.screen.item_picker.SFMItemPickerScreen;
import ca.teamdman.sfm.client.screen.workspace.SFMScreenMultiplexer;
import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;
import net.minecraft.client.Minecraft;
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
import net.minecraft.resources.ResourceLocation;
{% when "26.1.2" %}
import net.minecraft.resources.Identifier;
{% endcase %}
import org.jetbrains.annotations.Nullable;
import org.lwjgl.glfw.GLFW;

public record ConfigureItemPickerPuppetAction(View view) implements SFMPuppetAction {
    public enum View {
        GALLERY,
        DENSE_GRID,
        DENSE_TOOLTIP,
        WILDCARD_MATCHER,
        TAG_MATCHER,
        SEARCH_DISK,
        KEYBOARD_SELECTION,
        UNAVAILABLE,
        RESET,
        MULTIPLEXED_SEARCH
    }

    @Override
    public String description() { return "configure item picker view " + view; }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        SFMItemPickerPanel panel = findPanel();
        if (panel == null) throw new IllegalStateException("Expected item picker panel");
        switch (view) {
            case GALLERY -> {
                ensureDetailed(panel);
                panel.setQueryForAutomation("");
                panel.pressForAutomation(GLFW.GLFW_KEY_HOME, 0);
                assertSelected(panel, "sfm:disk");
                requireRegistryEntry(panel, "minecraft:chest");
                requireRegistryEntry(panel, "minecraft:diamond");
            }
            case DENSE_GRID -> {
                panel.setQueryForAutomation("");
                panel.pressForAutomation(GLFW.GLFW_KEY_HOME, 0);
                ensureDense(panel);
                if (panel.layout().columns() < 10) {
                    throw new IllegalStateException("Dense picker rendered only "
                            + panel.layout().columns() + " columns");
                }
                assertSelected(panel, "sfm:disk");
            }
            case DENSE_TOOLTIP -> {
                ensureDense(panel);
                panel.pressForAutomation(GLFW.GLFW_KEY_RIGHT, 0);
                assertSelected(panel, "minecraft:chest");
                panel.showSelectionTooltipForAutomation();
            }
            case WILDCARD_MATCHER -> {
                ensureDense(panel);
                panel.setQueryForAutomation("minecraft:*chest*");
                if (panel.model().filtered().size() < 2) {
                    throw new IllegalStateException("Wildcard matcher did not expose multiple chest items");
                }
                if (!panel.model().diagnostic().isEmpty()) {
                    throw new IllegalStateException(panel.model().diagnostic());
                }
            }
            case TAG_MATCHER -> {
                ensureDense(panel);
                panel.setQueryForAutomation("* WITH TAG #forge:chests");
                if (!panel.model().filtered().isEmpty()
                        || !panel.model().diagnostic().contains("until a world or server supplies registry tags")) {
                    throw new IllegalStateException("Title-screen tag availability diagnostic was not exposed");
                }
            }
            case SEARCH_DISK -> {
                ensureDetailed(panel);
                panel.setQueryForAutomation("sfm:disk");
                assertSelected(panel, "sfm:disk");
                if (panel.model().filtered().size() != 1) {
                    throw new IllegalStateException("Exact sfm:disk search returned "
                            + panel.model().filtered().size() + " entries");
                }
            }
            case KEYBOARD_SELECTION -> {
                ensureDetailed(panel);
                panel.setQueryForAutomation("");
                panel.pressForAutomation(GLFW.GLFW_KEY_HOME, 0);
                panel.pressForAutomation(GLFW.GLFW_KEY_RIGHT, 0);
                panel.pressForAutomation(GLFW.GLFW_KEY_RIGHT, 0);
                assertSelected(panel, "minecraft:compass");
                if (!panel.model().interaction().startsWith("Keyboard selected")) {
                    throw new IllegalStateException("Picker did not report keyboard selection");
                }
            }
            case UNAVAILABLE -> {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4" %}
                panel.showUnavailableForAutomation(new ResourceLocation("missing_theme:unavailable_icon"));
{% when "1.21", "1.21.1", "26.1.2" %}
                panel.showUnavailableForAutomation(SFMResourceLocation.parse("missing_theme:unavailable_icon"));
{% endcase %}
                assertSelected(panel, "minecraft:paper");
                if (!panel.model().diagnostic().contains("missing_theme:unavailable_icon")) {
                    throw new IllegalStateException("Missing item diagnostic was not retained");
                }
            }
            case RESET -> {
                panel.setQueryForAutomation("sfm:disk");
                panel.pressForAutomation(GLFW.GLFW_KEY_R, GLFW.GLFW_MOD_CONTROL);
                assertSelected(panel, "minecraft:paper");
                if (!panel.model().query().isEmpty() || !panel.model().diagnostic().isEmpty()) {
                    throw new IllegalStateException("Reset did not restore a clean fallback selection");
                }
            }
            case MULTIPLEXED_SEARCH -> {
                panel.setQueryForAutomation("chest");
                ensureDense(panel);
                assertSelected(panel, "minecraft:chest");
                if (!(Minecraft.getInstance().screen instanceof SFMScreenMultiplexer multiplexer)
                        || multiplexer.panels().size() != 2) {
                    throw new IllegalStateException("Picker is not hosted beside the prior screen panel");
                }
            }
        }
        return true;
    }

    private static void ensureDense(SFMItemPickerPanel panel) {
        if (panel.model().viewMode() != ca.teamdman.sfm.client.screen.item_picker.SFMItemPickerModel.ViewMode.DENSE_ICONS) {
            panel.pressForAutomation(GLFW.GLFW_KEY_G, GLFW.GLFW_MOD_CONTROL);
        }
    }

    private static void ensureDetailed(SFMItemPickerPanel panel) {
        if (panel.model().viewMode() != ca.teamdman.sfm.client.screen.item_picker.SFMItemPickerModel.ViewMode.DETAILED) {
            panel.pressForAutomation(GLFW.GLFW_KEY_G, GLFW.GLFW_MOD_CONTROL);
        }
    }

    static @Nullable SFMItemPickerPanel findPanel() {
        if (Minecraft.getInstance().screen instanceof SFMItemPickerScreen screen) return screen.panel();
        if (Minecraft.getInstance().screen instanceof SFMScreenMultiplexer multiplexer) {
            return multiplexer.panels().stream()
                    .filter(SFMItemPickerPanel.class::isInstance)
                    .map(SFMItemPickerPanel.class::cast)
                    .findFirst().orElse(null);
        }
        return null;
    }

    private static void assertSelected(SFMItemPickerPanel panel, String expected) {
        String actual = panel.model().selection().map(entry -> entry.itemId().toString()).orElse("<none>");
        if (!expected.equals(actual)) {
            throw new IllegalStateException("Expected picker selection " + expected + " but found " + actual);
        }
    }

    private static void requireRegistryEntry(SFMItemPickerPanel panel, String expected) {
        if (panel.model().entries().stream().noneMatch(entry -> expected.equals(entry.itemId().toString()))) {
            throw new IllegalStateException("Item registry picker omitted " + expected);
        }
    }
}
