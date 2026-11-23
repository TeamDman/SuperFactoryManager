{% project_file_if features.workspace_panels %}
package ca.teamdman.sfm.client.screen.workspace;

import org.junit.jupiter.api.Test;

import java.util.concurrent.atomic.AtomicReference;

import static org.junit.jupiter.api.Assertions.assertEquals;

class SFMWorkspacePanelIntentTests {
    private static final SFMWorkspacePanelId PANEL_ID = new SFMWorkspacePanelId(7);

    @Test
    void unhostedPanelsReceiveExplicitUnavailableResult() {
        SFMWorkspacePanelContext context = SFMWorkspacePanelContext.unhosted(PANEL_ID);

        assertEquals(
                SFMWorkspacePanelIntentResult.UNAVAILABLE,
                context.submit(new SFMWorkspacePanelIntent.Close())
        );
        assertEquals(
                SFMWorkspacePanelIntentResult.UNAVAILABLE,
                context.submit(new SFMWorkspacePanelIntent.OpenToSide(
                        SFMWorkspaceSide.RIGHT,
                        new SFMTestScreenPanel("side")
                ))
        );
        assertEquals(
                SFMWorkspacePanelIntentResult.UNAVAILABLE,
                context.submit(new SFMWorkspacePanelIntent.OpenAsTab(new SFMTestScreenPanel("tab")))
        );
    }

    @Test
    void contextBindsTheStableSourceIdToTypedIntent() {
        AtomicReference<SFMWorkspacePanelId> source = new AtomicReference<>();
        AtomicReference<SFMWorkspacePanelIntent> submitted = new AtomicReference<>();
        SFMWorkspacePanelContext context = new SFMWorkspacePanelContext(PANEL_ID, (id, intent) -> {
            source.set(id);
            submitted.set(intent);
            return SFMWorkspacePanelIntentResult.APPLIED;
        });
        SFMWorkspacePanelIntent intent = new SFMWorkspacePanelIntent.OpenAsTab(new SFMTestScreenPanel("tab"));

        assertEquals(SFMWorkspacePanelIntentResult.APPLIED, context.submit(intent));
        assertEquals(PANEL_ID, source.get());
        assertEquals(intent, submitted.get());
    }
{% if features.workspace_stack_controls %}

    @Test
    void dispatcherAppliesStackOpenSideMoveAndClose() {
        SFMScreenPanel left = new SFMTestScreenPanel("left");
        SFMScreenPanel right = new SFMTestScreenPanel("right");
        SFMWorkspaceLayout layout = SFMWorkspaceLayout.sideBySide(left, right);
        SFMWorkspacePanelId source = layout.focusedPanel();

        SFMWorkspacePanelIntentDispatcher.Outcome tab = SFMWorkspacePanelIntentDispatcher.apply(
                layout,
                source,
                new SFMWorkspacePanelIntent.OpenAsTab(new SFMTestScreenPanel("tab"))
        );
        assertEquals(SFMWorkspacePanelIntentResult.APPLIED, tab.result());
        assertEquals(3, layout.panels().size());
        assertEquals(2, layout.slotEntries(source).size());

        SFMWorkspacePanelId sideSource = layout.focusedPanel();
        SFMWorkspacePanelIntentDispatcher.Outcome opened = SFMWorkspacePanelIntentDispatcher.apply(
                layout,
                sideSource,
                new SFMWorkspacePanelIntent.OpenToSide(SFMWorkspaceSide.RIGHT, new SFMTestScreenPanel("side"))
        );
        assertEquals(SFMWorkspacePanelIntentResult.APPLIED, opened.result());
        assertEquals(opened.inserted(), layout.focusedPanel());
        assertEquals(4, layout.panels().size());

        SFMWorkspacePanelIntentDispatcher.Outcome closed = SFMWorkspacePanelIntentDispatcher.apply(
                layout,
                opened.inserted(),
                new SFMWorkspacePanelIntent.Close()
        );
        assertEquals(SFMWorkspacePanelIntentResult.APPLIED, closed.result());
        assertEquals(opened.inserted(), closed.removed());
        assertEquals(3, layout.panels().size());
        assertEquals(layout.visiblePanels().get(1).id(), layout.focusedPanel());
        assertEquals(
                SFMWorkspacePanelIntentResult.UNAVAILABLE,
                SFMWorkspacePanelIntentDispatcher.apply(
                        layout,
                        opened.inserted(),
                        new SFMWorkspacePanelIntent.Close()
                ).result());
    }
{% else %}

    @Test
    void linearDispatcherAppliesSideAndCloseButRejectsTabsExplicitly() {
        SFMScreenPanel left = new SFMTestScreenPanel("left");
        SFMScreenPanel right = new SFMTestScreenPanel("right");
        SFMWorkspaceLayout layout = SFMWorkspaceLayout.sideBySide(left, right);
        SFMWorkspacePanelId source = layout.focusedPanel();

        assertEquals(
                SFMWorkspacePanelIntentResult.UNSUPPORTED,
                SFMWorkspacePanelIntentDispatcher.apply(
                        layout,
                        source,
                        new SFMWorkspacePanelIntent.OpenAsTab(new SFMTestScreenPanel("tab"))
                ).result());
        SFMWorkspacePanelIntentDispatcher.Outcome opened = SFMWorkspacePanelIntentDispatcher.apply(
                layout,
                source,
                new SFMWorkspacePanelIntent.OpenToSide(SFMWorkspaceSide.RIGHT, new SFMTestScreenPanel("side"))
        );
        assertEquals(SFMWorkspacePanelIntentResult.APPLIED, opened.result());
        assertEquals(opened.inserted(), layout.focusedPanel());
        assertEquals(3, layout.panels().size());

        SFMWorkspacePanelIntentDispatcher.Outcome closed = SFMWorkspacePanelIntentDispatcher.apply(
                layout,
                opened.inserted(),
                new SFMWorkspacePanelIntent.Close()
        );
        assertEquals(SFMWorkspacePanelIntentResult.APPLIED, closed.result());
        assertEquals(opened.inserted(), closed.removed());
        assertEquals(2, layout.panels().size());
        assertEquals(source, layout.focusedPanel());
        assertEquals(
                SFMWorkspacePanelIntentResult.UNAVAILABLE,
                SFMWorkspacePanelIntentDispatcher.apply(
                        layout,
                        opened.inserted(),
                        new SFMWorkspacePanelIntent.Close()
                ).result());
    }
{% endif %}
{% if features.workspace_stack_controls %}

    @Test
    void dispatcherMovesAnExactEntryIntoAnExactDestinationPane() {
        SFMWorkspaceLayout layout = SFMWorkspaceLayout.sideBySide(
                new SFMTestScreenPanel("left"),
                new SFMTestScreenPanel("right")
        );
        SFMWorkspacePanelId source = layout.visiblePanels().get(0).id();
        SFMWorkspacePanelId destination = layout.visiblePanels().get(1).id();

        SFMWorkspacePanelIntentDispatcher.Outcome outcome =
                SFMWorkspacePanelIntentDispatcher.apply(
                        layout,
                        source,
                        new SFMWorkspacePanelIntent.MoveToStack(destination)
                );

        assertEquals(SFMWorkspacePanelIntentResult.APPLIED, outcome.result());
        assertEquals(1, layout.visiblePanels().size());
        assertEquals(2, layout.slotEntries(source).size());
        assertEquals(layout.stackId(source), layout.stackId(destination));
        assertEquals(source, layout.focusedPanel());
    }
{% else %}
{% endif %}
{% if features.workspace_stack_controls %}

    @Test
    void movingBetweenEntriesAlreadyInOnePaneIsANonDestructiveNoOp() {
        SFMWorkspaceLayout layout = SFMWorkspaceLayout.single(new SFMTestScreenPanel("first"));
        SFMWorkspacePanelId first = layout.focusedPanel();
        SFMWorkspacePanelId second = layout.pushToFocusedStack(
                new SFMTestScreenPanel("second"),
                SFMWorkspacePanelMetadata.ordinary()
        );
        long revision = layout.mutationRevision();

        SFMWorkspacePanelIntentDispatcher.Outcome outcome =
                SFMWorkspacePanelIntentDispatcher.apply(
                        layout,
                        first,
                        new SFMWorkspacePanelIntent.MoveToStack(second)
                );

        assertEquals(SFMWorkspacePanelIntentResult.UNAVAILABLE, outcome.result());
        assertEquals(2, layout.allPanels().size());
        assertEquals(revision, layout.mutationRevision());
        assertEquals(layout.stackId(first), layout.stackId(second));
    }
{% else %}
{% endif %}

}
