{% project_file_if features.file_explorer or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.legacy_file_explorer or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.workspace_panels %}
package ca.teamdman.sfm.client.screen.file_explorer;

import ca.teamdman.sfm.client.screen.workspace.SFMScreenPanelBounds;
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspaceLayout;
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspacePanelContext;
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspacePanelIntentDispatcher;
import org.junit.jupiter.api.Test;
{% if features.workspace_panel_reopening %}
import org.junit.jupiter.api.io.TempDir;
{% endif %}
{% if features.workspace_panel_reopening %}
import java.nio.file.Files;
import java.nio.file.Path;
{% endif %}
import java.util.List;
import java.util.Map;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
{% if features.workspace_panel_reopening %}
import static org.junit.jupiter.api.Assertions.assertNotSame;
{% endif %}
import static org.junit.jupiter.api.Assertions.assertSame;
{% if features.workspace_panel_reopening %}
import static org.junit.jupiter.api.Assertions.assertTrue;
{% endif %}

class SFMFileExplorerWorkspaceTests {
{% if features.workspace_panel_reopening %}
    @TempDir Path temp;

{% endif %}
    @Test
    void firstOpenSplitsOnceAndSecondOpenReusesSameViewerAndId() {
        SFMFileExplorerSource source = new SFMFileExplorerSource() {
            @Override public String displayName() { return "test"; }
            @Override public SFMFileExplorerSnapshot snapshot() { return SFMFileExplorerSnapshot.ready(List.of()); }
            @Override public SFMFileReadResult readText(String logicalPath) {
                return SFMFileReadResult.ready("content:" + logicalPath);
            }
        };
        SFMFileExplorerWorkspace.Controller controller = new SFMFileExplorerWorkspace.Controller();
        SFMFileExplorerPanel explorer = new SFMFileExplorerPanel(source, controller::open);
        controller.attachExplorer(explorer);
        SFMWorkspaceLayout layout = SFMWorkspaceLayout.single(explorer);
        var explorerId = layout.focusedPanel();
        explorer.opened(null, new SFMScreenPanelBounds(0, 0, 100, 40),
                new SFMWorkspacePanelContext(explorerId,
                        (id, intent) -> SFMWorkspacePanelIntentDispatcher.apply(layout, id, intent).result()));
        SFMFileExplorerEntry first = SFMFileExplorerEntry.file("first.txt", "first.txt");
        SFMFileExplorerEntry second = SFMFileExplorerEntry.file("second.txt", "second.txt");

        controller.open(new SFMFileExplorerModel.OpenIntent("test", first));
        SFMReadOnlyTextPanel viewer = controller.viewer();
        assertNotNull(viewer);
        assertEquals(2, layout.panels().size());
        var viewerId = layout.focusedPanel();
        Map<?, ?> firstBounds = layout.bounds(new SFMScreenPanelBounds(0, 0, 102, 40), 2);
        assertEquals(2, firstBounds.size());

        controller.open(new SFMFileExplorerModel.OpenIntent("test", second));
        assertSame(viewer, controller.viewer());
        assertEquals(viewerId, layout.focusedPanel());
        assertEquals(2, layout.panels().size());
        assertEquals("second.txt", viewer.path());
        assertEquals("content:second.txt", viewer.text());
    }

    @Test
    void viewerReplacementResetsScrollWithoutLifecycleReplacement() {
        SFMReadOnlyTextPanel viewer = new SFMReadOnlyTextPanel(() -> {}, paths -> {});
        viewer.show("test", SFMFileExplorerEntry.file("one.txt", "one.txt"), "one\ntwo\nthree");
        viewer.keyPressed(org.lwjgl.glfw.GLFW.GLFW_KEY_DOWN, 0, 0);
        assertEquals(1, viewer.firstLine());
        viewer.show("test", SFMFileExplorerEntry.file("two.txt", "two.txt"), "replacement");
        assertEquals(0, viewer.firstLine());
        assertEquals("two.txt", viewer.path());
        assertEquals("replacement", viewer.text());
    }
{% if features.workspace_panel_reopening %}

    @Test
    void typedSourceRecipeSharesOnlyImmutableRootAddressAndRebuildsExplorerState() throws Exception {
        Path root = Files.createDirectory(temp.resolve("root"));
        Files.writeString(root.resolve("first.txt"), "first");
        SFMFileExplorerPanelRecipe recipe = SFMFileExplorerPanelRecipe
                .from(new SFMPathFileExplorerSource(root))
                .orElseThrow();

        SFMFileExplorerPanel first = (SFMFileExplorerPanel) recipe.reopen();
        SFMFileExplorerPanel second = (SFMFileExplorerPanel) recipe.reopen();

        assertNotSame(first, second);
        assertNotSame(first.model(), second.model());
        assertNotSame(first.model().source(), second.model().source());
        assertEquals(root.toAbsolutePath().normalize(),
                ((SFMPathFileExplorerSource) first.model().source()).root());
        assertEquals(root.toAbsolutePath().normalize(),
                ((SFMPathFileExplorerSource) second.model().source()).root());
    }

    @Test
    void unsupportedCallbackSourceDoesNotAcquireAnOpaqueRecipe() {
        SFMFileExplorerSource source = new SFMFileExplorerSource() {
            @Override public String displayName() { return "callback"; }
            @Override public SFMFileExplorerSnapshot snapshot() {
                return SFMFileExplorerSnapshot.ready(List.of());
            }
        };

        assertTrue(SFMFileExplorerPanelRecipe.from(source).isEmpty());
    }

{% endif %}
}
