{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_119 and features.dev_core %}
{% project_file_if features.dev_explorer_editor %}
package ca.teamdman.sfm.client.screen.workspace;

import ca.teamdman.sfm.client.input.SFMPointerInputModifiers;
import ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastQueue;
import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.Minecraft;
import net.minecraft.network.chat.Component;
import org.junit.jupiter.api.Test;
import org.lwjgl.glfw.GLFW;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicLong;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

class SFMScreenMultiplexerScrollScaleTests {
    @Test
    void controlScrollAdjustsOnlyHoveredPanelAndClampsWithShake() {
        ScrollProbePanel left = new ScrollProbePanel("left", -1);
        ScrollProbePanel right = new ScrollProbePanel("right", -1);
        SFMWorkspaceLayout layout = SFMWorkspaceLayout.sideBySide(left, right);
        SFMScreenMultiplexer workspace = SFMHeadlessWorkspaceTestSupport.create(layout);
        FakeScrollScaleHost host = new FakeScrollScaleHost(4, 2, 2);
        AtomicLong clock = new AtomicLong(1_000_000L);
        workspace.setScrollScaleHostForTesting(host);
        workspace.setToastQueueForTesting(new SFMWorkspaceToastQueue(clock::get));

        SFMWorkspacePanelId leftId = entryFor(layout, left).id();
        SFMWorkspacePanelId rightId = entryFor(layout, right).id();
        assertSame(right, workspace.focusedPanelInstance());

        assertTrue(SFMPointerInputModifiers.during(
                GLFW.GLFW_MOD_CONTROL,
                () -> workspace.mouseScrolled(40, 80, 1.0D)
        ));
        assertEquals(3, layout.entry(leftId).metadata().guiScaleOverride());
        assertNull(layout.entry(rightId).metadata().guiScaleOverride());
        assertEquals(2, host.configured);
        assertEquals(0, host.setCount);
        assertTrue(left.scrollDeltas.isEmpty());
        assertSame(right, workspace.focusedPanelInstance());
        clock.addAndGet(6_000_000L);
        SFMWorkspaceToastQueue.Snapshot stepToast = workspace.latestWorkspaceToast().orElseThrow();
        assertEquals("gui scale 3", stepToast.text());
        assertEquals(0, stepToast.shakeOffset());

        assertTrue(SFMPointerInputModifiers.during(
                GLFW.GLFW_MOD_CONTROL,
                () -> workspace.mouseScrolled(40, 80, 1.0D)
        ));
        assertEquals(4, layout.entry(leftId).metadata().guiScaleOverride());

        assertTrue(SFMPointerInputModifiers.during(
                GLFW.GLFW_MOD_CONTROL,
                () -> workspace.mouseScrolled(40, 80, 1.0D)
        ));
        assertEquals(4, layout.entry(leftId).metadata().guiScaleOverride());
        clock.addAndGet(6_000_000L);
        SFMWorkspaceToastQueue.Snapshot maxShakeToast = workspace.latestWorkspaceToast().orElseThrow();
        assertEquals("gui scale 4", maxShakeToast.text());
        assertNotEquals(0, maxShakeToast.shakeOffset());

        for (int i = 0; i < 3; i++) {
            assertTrue(SFMPointerInputModifiers.during(
                    GLFW.GLFW_MOD_CONTROL,
                    () -> workspace.mouseScrolled(40, 80, -1.0D)
            ));
        }
        assertEquals(1, layout.entry(leftId).metadata().guiScaleOverride());

        assertTrue(SFMPointerInputModifiers.during(
                GLFW.GLFW_MOD_CONTROL,
                () -> workspace.mouseScrolled(40, 80, -1.0D)
        ));
        assertEquals(1, layout.entry(leftId).metadata().guiScaleOverride());
        clock.addAndGet(6_000_000L);
        SFMWorkspaceToastQueue.Snapshot minShakeToast = workspace.latestWorkspaceToast().orElseThrow();
        assertEquals("gui scale 1", minShakeToast.text());
        assertNotEquals(0, minShakeToast.shakeOffset());
        assertTrue(left.scrollDeltas.isEmpty());
        assertTrue(right.scrollDeltas.isEmpty());
    }

    @Test
    void controlScrollOverCanvasZoomsPanelWhileOverUiControlScalesPanel() {
        ScrollProbePanel editor = new ScrollProbePanel("editor", 140);
        SFMWorkspaceLayout layout = SFMWorkspaceLayout.single(editor);
        SFMScreenMultiplexer workspace = SFMHeadlessWorkspaceTestSupport.create(layout);
        FakeScrollScaleHost host = new FakeScrollScaleHost(4, 2, 2);
        workspace.setScrollScaleHostForTesting(host);
        SFMWorkspacePanelId editorId = entryFor(layout, editor).id();

        assertTrue(SFMPointerInputModifiers.during(
                GLFW.GLFW_MOD_CONTROL,
                () -> workspace.mouseScrolled(80, 60, 1.0D)
        ));
        assertEquals(List.of(1.0D), editor.scrollDeltas);
        assertNull(layout.entry(editorId).metadata().guiScaleOverride());
        assertEquals(0, host.setCount);

        assertTrue(SFMPointerInputModifiers.during(
                GLFW.GLFW_MOD_CONTROL,
                () -> workspace.mouseScrolled(80, 160, 1.0D)
        ));
        assertEquals(List.of(1.0D), editor.scrollDeltas);
        assertEquals(3, layout.entry(editorId).metadata().guiScaleOverride());
        assertEquals(0, host.setCount);
    }

    @Test
    void controlShiftScrollAdjustsGlobalGuiScaleAnywhereMonotonically() {
        ScrollProbePanel editor = new ScrollProbePanel("editor", 140);
        ScrollProbePanel explorer = new ScrollProbePanel("explorer", -1);
        SFMWorkspaceLayout layout = SFMWorkspaceLayout.sideBySide(editor, explorer);
        SFMScreenMultiplexer workspace = SFMHeadlessWorkspaceTestSupport.create(layout);
        FakeScrollScaleHost host = new FakeScrollScaleHost(4, 0, 4);
        AtomicLong clock = new AtomicLong(1_000_000L);
        workspace.setScrollScaleHostForTesting(host);
        workspace.setToastQueueForTesting(new SFMWorkspaceToastQueue(clock::get));

        int ctrlShift = GLFW.GLFW_MOD_CONTROL | GLFW.GLFW_MOD_SHIFT;

        assertTrue(SFMPointerInputModifiers.during(
                ctrlShift,
                () -> workspace.mouseScrolled(40, 60, 1.0D)
        ));
        assertEquals(0, host.configured, "scroll up from Auto at max must not shrink to scale 1");
        assertEquals(0, host.setCount);
        assertTrue(editor.scrollDeltas.isEmpty());
        clock.addAndGet(6_000_000L);
        SFMWorkspaceToastQueue.Snapshot autoShake = workspace.latestWorkspaceToast().orElseThrow();
        assertEquals("global gui scale auto (4)", autoShake.text());
        assertNotEquals(0, autoShake.shakeOffset());

        assertTrue(SFMPointerInputModifiers.during(
                ctrlShift,
                () -> workspace.mouseScrolled(40, 60, -1.0D)
        ));
        assertEquals(3, host.configured);
        assertEquals(1, host.setCount);
        assertTrue(editor.scrollDeltas.isEmpty());
        assertNull(entryFor(layout, editor).metadata().guiScaleOverride());
        clock.addAndGet(6_000_000L);
        SFMWorkspaceToastQueue.Snapshot stepped = workspace.latestWorkspaceToast().orElseThrow();
        assertEquals("global gui scale 3", stepped.text());
        assertEquals(0, stepped.shakeOffset());

        assertTrue(SFMPointerInputModifiers.during(
                ctrlShift,
                () -> workspace.mouseScrolled(260, 60, -1.0D)
        ));
        assertEquals(2, host.configured);
        assertTrue(explorer.scrollDeltas.isEmpty());

        assertTrue(SFMPointerInputModifiers.during(
                ctrlShift,
                () -> workspace.mouseScrolled(999, 999, -1.0D)
        ));
        assertEquals(1, host.configured);

        assertTrue(SFMPointerInputModifiers.during(
                ctrlShift,
                () -> workspace.mouseScrolled(999, 999, -1.0D)
        ));
        assertEquals(1, host.configured, "scroll down at minimum 1 must clamp instead of wrapping to Auto");
        assertEquals(3, host.setCount);
        clock.addAndGet(6_000_000L);
        SFMWorkspaceToastQueue.Snapshot minShake = workspace.latestWorkspaceToast().orElseThrow();
        assertEquals("global gui scale 1", minShake.text());
        assertNotEquals(0, minShake.shakeOffset());

        assertTrue(SFMPointerInputModifiers.during(
                ctrlShift,
                () -> workspace.mouseScrolled(999, 999, 1.0D)
        ));
        assertEquals(2, host.configured);
        assertEquals(4, host.setCount);
    }

    @Test
    void controlScrollOverEmptySpaceIsNoOp() {
        ScrollProbePanel panel = new ScrollProbePanel("only", -1);
        SFMWorkspaceLayout layout = SFMWorkspaceLayout.single(panel);
        SFMScreenMultiplexer workspace = SFMHeadlessWorkspaceTestSupport.create(layout);
        FakeScrollScaleHost host = new FakeScrollScaleHost(4, 2, 2);
        workspace.setScrollScaleHostForTesting(host);

        assertFalse(SFMPointerInputModifiers.during(
                GLFW.GLFW_MOD_CONTROL,
                () -> workspace.mouseScrolled(500, 500, 1.0D)
        ));
        assertNull(entryFor(layout, panel).metadata().guiScaleOverride());
        assertEquals(0, host.setCount);
        assertTrue(panel.scrollDeltas.isEmpty());
    }

    @Test
    void plainScrollAndShiftScrollForwardToPanelWithoutScaling() {
        ScrollProbePanel panel = new ScrollProbePanel("panel", -1);
        SFMWorkspaceLayout layout = SFMWorkspaceLayout.single(panel);
        SFMScreenMultiplexer workspace = SFMHeadlessWorkspaceTestSupport.create(layout);
        FakeScrollScaleHost host = new FakeScrollScaleHost(4, 2, 2);
        workspace.setScrollScaleHostForTesting(host);

        assertTrue(SFMPointerInputModifiers.during(
                0,
                () -> workspace.mouseScrolled(80, 80, -1.0D)
        ));
        assertTrue(SFMPointerInputModifiers.during(
                GLFW.GLFW_MOD_SHIFT,
                () -> workspace.mouseScrolled(80, 80, 1.0D)
        ));
        assertEquals(List.of(-1.0D, 1.0D), panel.scrollDeltas);
        assertNull(entryFor(layout, panel).metadata().guiScaleOverride());
        assertEquals(0, host.setCount);
    }

    private static SFMWorkspaceLayout.PanelEntry entryFor(
            SFMWorkspaceLayout layout,
            SFMScreenPanel panel
    ) {
        return layout.panels().stream()
                .filter(candidate -> candidate.panel() == panel)
                .findFirst()
                .orElseThrow();
    }

    private static final class FakeScrollScaleHost implements SFMScreenMultiplexer.ScrollScaleHost {
        private final int maximum;
        private int configured;
        private int effective;
        private int setCount;

        private FakeScrollScaleHost(int maximum, int configured, int effective) {
            this.maximum = maximum;
            this.configured = configured;
            this.effective = effective;
        }

        @Override
        public int maximumGuiScale() {
            return maximum;
        }

        @Override
        public int configuredGlobalGuiScale() {
            return configured;
        }

        @Override
        public int effectiveGlobalGuiScale(int max) {
            return Math.min(max, effective);
        }

        @Override
        public void setGlobalGuiScale(int scale) {
            configured = scale;
            effective = scale;
            setCount++;
        }
    }

    private static final class ScrollProbePanel implements SFMScreenPanel {
        private final String name;
        private final int canvasBottomExclusive;
        private final List<Double> scrollDeltas = new ArrayList<>();

        private ScrollProbePanel(String name, int canvasBottomExclusive) {
            this.name = name;
            this.canvasBottomExclusive = canvasBottomExclusive;
        }

        @Override
        public Component title() {
            return Component.literal(name);
        }

        @Override
        public boolean handlesControlScrollZoomAt(double mouseX, double mouseY) {
            return canvasBottomExclusive > 0 && mouseY >= 0 && mouseY < canvasBottomExclusive;
        }

        @Override
        public boolean mouseScrolled(double mouseX, double mouseY, double delta) {
            scrollDeltas.add(delta);
            return true;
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
