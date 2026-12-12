{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_119 and features.dev_core %}
{% project_file_if features.dev_explorer_editor %}
package ca.teamdman.sfm.client.screen.workspace;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.Minecraft;
import net.minecraft.network.chat.Component;
import org.junit.jupiter.api.Test;
import org.lwjgl.glfw.GLFW;

import java.util.concurrent.atomic.AtomicInteger;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

class SFMScreenMultiplexerEscapeCloseTests {
    @Test
    void escapeClosesFocusedPanelFirstAndClosesScreenWhenNoPanelsRemain() {
        EscapeProbePanel left = new EscapeProbePanel("left", 0);
        EscapeProbePanel right = new EscapeProbePanel("right", 0);
        SFMWorkspaceLayout layout = SFMWorkspaceLayout.sideBySide(left, right);
        SFMScreenMultiplexer workspace = SFMHeadlessWorkspaceTestSupport.create(layout);

        assertSame(right, workspace.focusedPanelInstance());

        assertTrue(workspace.keyPressed(GLFW.GLFW_KEY_ESCAPE, 0, 0));
        assertEquals(1, right.closeCount());
        assertEquals(0, left.closeCount());
        assertEquals(1, workspace.panels().size());
        assertSame(left, workspace.focusedPanelInstance());
        assertFalse(workspace.isClosing(), "multiplexer must remain open while panels remain");

        assertTrue(workspace.keyPressed(GLFW.GLFW_KEY_ESCAPE, 0, 0));
        assertEquals(1, left.closeCount(), "closing the final panel must close it exactly once");
        assertTrue(workspace.panels().isEmpty());
        assertTrue(workspace.isClosing(), "closing the last panel must close the multiplexer screen");
    }

    @Test
    void escapeClosesStackedEntriesBeforeNeighborAndScreen() {
        EscapeProbePanel bottom = new EscapeProbePanel("bottom", 0);
        EscapeProbePanel top = new EscapeProbePanel("top", 0);
        EscapeProbePanel neighbor = new EscapeProbePanel("neighbor", 0);
        SFMWorkspaceLayout layout = SFMWorkspaceLayout.group(SFMWorkspaceLayout.horizontal(
                SFMWorkspaceLayout.stack(
                        1,
                        SFMWorkspaceLayout.panel(bottom),
                        SFMWorkspaceLayout.panel(top)
                ),
                SFMWorkspaceLayout.panel(neighbor)
        ));
        SFMScreenMultiplexer workspace = SFMHeadlessWorkspaceTestSupport.create(layout);
        SFMWorkspacePanelId topId = layout.panels().stream()
                .filter(entry -> entry.panel() == top)
                .findFirst()
                .orElseThrow()
                .id();
        assertTrue(workspace.focusPanel(topId));

        assertTrue(workspace.keyPressed(GLFW.GLFW_KEY_ESCAPE, 0, 0));
        assertEquals(1, top.closeCount());
        assertEquals(0, bottom.closeCount());
        assertEquals(0, neighbor.closeCount());
        assertSame(bottom, workspace.focusedPanelInstance());
        assertFalse(workspace.isClosing());

        assertTrue(workspace.keyPressed(GLFW.GLFW_KEY_ESCAPE, 0, 0));
        assertEquals(1, bottom.closeCount());
        assertEquals(0, neighbor.closeCount());
        assertSame(neighbor, workspace.focusedPanelInstance());
        assertFalse(workspace.isClosing());

        assertTrue(workspace.keyPressed(GLFW.GLFW_KEY_ESCAPE, 0, 0));
        assertEquals(1, neighbor.closeCount());
        assertTrue(workspace.panels().isEmpty());
        assertTrue(workspace.isClosing());
    }

    @Test
    void escapeOnEmptyWorkspaceClosesMultiplexerScreenDirectly() {
        EscapeProbePanel panel = new EscapeProbePanel("only", 0);
        SFMWorkspaceLayout layout = SFMWorkspaceLayout.single(panel);
        assertTrue(layout.remove(layout.focusedPanel()));
        SFMScreenMultiplexer workspace = SFMHeadlessWorkspaceTestSupport.create(layout);

        assertTrue(workspace.panels().isEmpty());
        assertTrue(workspace.keyPressed(GLFW.GLFW_KEY_ESCAPE, 0, 0));
        assertTrue(workspace.isClosing());
    }

    @Test
    void escapeConsumedByFocusedPanelDoesNotCloseUntilPanelLetsItFallThrough() {
        EscapeProbePanel panel = new EscapeProbePanel("consumer", 1);
        SFMWorkspaceLayout layout = SFMWorkspaceLayout.single(panel);
        SFMScreenMultiplexer workspace = SFMHeadlessWorkspaceTestSupport.create(layout);

        assertTrue(workspace.keyPressed(GLFW.GLFW_KEY_ESCAPE, 0, 0));
        assertEquals(0, panel.closeCount());
        assertEquals(1, workspace.panels().size());
        assertFalse(workspace.isClosing());

        assertTrue(workspace.keyPressed(GLFW.GLFW_KEY_ESCAPE, 0, 0));
        assertEquals(1, panel.closeCount());
        assertTrue(workspace.panels().isEmpty());
        assertTrue(workspace.isClosing());
    }

    private static final class EscapeProbePanel implements SFMScreenPanel {
        private final String name;
        private int escapesToConsume;
        private final AtomicInteger closeCount = new AtomicInteger();

        private EscapeProbePanel(String name, int escapesToConsume) {
            this.name = name;
            this.escapesToConsume = escapesToConsume;
        }

        private int closeCount() {
            return closeCount.get();
        }

        @Override
        public Component title() {
            return Component.literal(name);
        }

        @Override
        public boolean keyPressed(int keyCode, int scanCode, int modifiers) {
            if (keyCode == GLFW.GLFW_KEY_ESCAPE && escapesToConsume > 0) {
                escapesToConsume--;
                return true;
            }
            return false;
        }

        @Override
        public void closed() {
            closeCount.incrementAndGet();
        }

        @Override
        public void render(
                PoseStack poseStack,
                Minecraft minecraft,
                SFMScreenPanelBounds bounds,
                int mouseX,
                int mouseY,
                float partialTick,
                boolean focused
        ) {
        }
    }
}
