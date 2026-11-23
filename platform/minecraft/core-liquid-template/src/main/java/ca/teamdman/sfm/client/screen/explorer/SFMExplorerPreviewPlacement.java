{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.workspace_panels or targets.mc_1_21_1 %}
{% project_file_if features.client_control_cli or features.explorer_compaction or features.explorer_navigation or features.explorer_search or features.file_explorer or features.java_symbols or features.registry_explorer or features.release_review or features.workspace_counterfactuals or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.explorer;

{% if features.inspection_workspace or features.editor_document_panels and features.workspace_directional_opening and features.workspace_panel_metadata and features.workspace_panel_reopening and features.workspace_stack_controls and features.workspace_panel_actions %}
import ca.teamdman.sfm.client.screen.text_editor.SFMTextDocumentPanelState;
import ca.teamdman.sfm.client.screen.workspace.SFMPanelReopenRecipe;
import ca.teamdman.sfm.client.screen.workspace.SFMScreenMultiplexer;
import ca.teamdman.sfm.client.screen.workspace.SFMScreenPanel;
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspacePanelId;
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspacePanelIntentResult;
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspacePanelMetadata;
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspaceSide;
import org.jetbrains.annotations.Nullable;

import java.util.Comparator;
import java.util.List;
import java.util.Objects;
import java.util.Optional;

{% endif %}
/**
 * Places addressed documents without treating arbitrary panels as disposable.
 *
 * <p>Only an immutable text editor carrying this explorer's typed preview
 * ownership may be retired during a preview update. Terminals, writable
 * editors, and unrelated panels are never replacement candidates.</p>
 */
public final class SFMExplorerPreviewPlacement {
    public enum Mode {
        PREVIEW,
        FOCUS_PREVIEW,
        ADJACENT
    }

{% if features.inspection_workspace or features.editor_document_panels and features.workspace_directional_opening and features.workspace_panel_metadata and features.workspace_panel_reopening and features.workspace_stack_controls and features.workspace_panel_actions %}
    public record Result(
            SFMWorkspacePanelIntentResult outcome,
            @Nullable SFMWorkspacePanelId openedPanelId,
            boolean reusedOwnedPreview
    ) {
        public boolean applied() {
            return outcome == SFMWorkspacePanelIntentResult.APPLIED;
        }
    }

    private SFMExplorerPreviewPlacement() {
    }

    /** Narrow host seam so placement policy is testable without bootstrapping Minecraft's Screen globals. */
    interface Workspace {
        boolean containsPanel(SFMWorkspacePanelId panelId);

        SFMWorkspacePanelIntentResult openToSide(
                SFMWorkspacePanelId source,
                SFMWorkspaceSide side,
                SFMScreenPanel panel,
                SFMWorkspacePanelMetadata metadata,
                @Nullable SFMPanelReopenRecipe reopenRecipe
        );

        SFMWorkspacePanelIntentResult openIntoSlot(
                SFMWorkspacePanelId slot,
                SFMScreenPanel panel,
                SFMWorkspacePanelMetadata metadata,
                @Nullable SFMPanelReopenRecipe reopenRecipe
        );

        SFMWorkspacePanelIntentResult closePanel(SFMWorkspacePanelId panelId);

        boolean focusPanel(SFMWorkspacePanelId panelId);

        SFMWorkspacePanelId focusedPanelId();

        List<SFMWorkspacePanelId> panelIds();

        @Nullable SFMWorkspacePanelMetadata panelMetadata(SFMWorkspacePanelId panelId);

        @Nullable SFMScreenPanel panelInstance(SFMWorkspacePanelId panelId);
    }

    public static Result place(
            SFMScreenMultiplexer workspace,
            SFMWorkspacePanelId explorerPanelId,
            String explorerId,
            Mode mode,
            SFMScreenPanel documentPanel,
            @Nullable SFMPanelReopenRecipe reopenRecipe
    ) {
        return place(workspace, explorerPanelId, explorerId, mode, documentPanel, reopenRecipe, Optional.empty());
    }

    public static Result place(
            SFMScreenMultiplexer workspace,
            SFMWorkspacePanelId explorerPanelId,
            String explorerId,
            Mode mode,
            SFMScreenPanel documentPanel,
            @Nullable SFMPanelReopenRecipe reopenRecipe,
            Optional<String> presentationIdentity
    ) {
        return place(
                new MultiplexerWorkspace(Objects.requireNonNull(workspace, "workspace")),
                explorerPanelId,
                explorerId,
                mode,
                documentPanel,
                reopenRecipe,
                presentationIdentity
        );
    }

    static Result place(
            Workspace workspace,
            SFMWorkspacePanelId explorerPanelId,
            String explorerId,
            Mode mode,
            SFMScreenPanel documentPanel,
            @Nullable SFMPanelReopenRecipe reopenRecipe
    ) {
        return place(
                workspace,
                explorerPanelId,
                explorerId,
                mode,
                documentPanel,
                reopenRecipe,
                Optional.empty()
        );
    }

    static Result place(
            Workspace workspace,
            SFMWorkspacePanelId explorerPanelId,
            String explorerId,
            Mode mode,
            SFMScreenPanel documentPanel,
            @Nullable SFMPanelReopenRecipe reopenRecipe,
            Optional<String> presentationIdentity
    ) {
        Objects.requireNonNull(workspace, "workspace");
        Objects.requireNonNull(explorerPanelId, "explorerPanelId");
        Objects.requireNonNull(explorerId, "explorerId");
        Objects.requireNonNull(mode, "mode");
        Objects.requireNonNull(documentPanel, "documentPanel");
        presentationIdentity = Objects.requireNonNull(presentationIdentity, "presentationIdentity")
                .map(String::strip)
                .filter(value -> !value.isEmpty());
        if (!workspace.containsPanel(explorerPanelId)) {
            return new Result(SFMWorkspacePanelIntentResult.UNAVAILABLE, null, false);
        }

        if (mode == Mode.ADJACENT) {
            SFMWorkspacePanelIntentResult outcome = workspace.openToSide(
                    explorerPanelId,
                    SFMWorkspaceSide.RIGHT,
                    documentPanel,
                    SFMWorkspacePanelMetadata.ordinary(),
                    reopenRecipe
            );
            return new Result(
                    outcome,
                    outcome == SFMWorkspacePanelIntentResult.APPLIED
                            ? workspace.focusedPanelId()
                            : null,
                    false
            );
        }

        List<SFMWorkspacePanelId> reusable = workspace.panelIds().stream()
                .filter(id -> {
                    SFMWorkspacePanelMetadata metadata = workspace.panelMetadata(id);
                    SFMScreenPanel panel = workspace.panelInstance(id);
                    return metadata != null
                            && metadata.isExplorerPreviewOwnedBy(explorerId)
                            && panel instanceof SFMTextDocumentPanelState editor
                            && editor.isReadOnly();
                })
                .sorted(Comparator.comparingLong(SFMWorkspacePanelId::value).reversed())
                .toList();
        if (presentationIdentity.isPresent()) {
            String exactIdentity = presentationIdentity.orElseThrow();
            SFMWorkspacePanelId existing = reusable.stream()
                    .filter(id -> {
                        SFMWorkspacePanelMetadata metadata = workspace.panelMetadata(id);
                        return metadata != null && metadata.isExplorerPreview(explorerId, exactIdentity);
                    })
                    .findFirst()
                    .orElse(null);
            if (existing != null) {
                // Activate the reused tab even when keyboard focus must remain in the Explorer.
                boolean focused = workspace.focusPanel(existing);
                if (focused && mode == Mode.PREVIEW) focused = workspace.focusPanel(explorerPanelId);
                return new Result(
                        focused ? SFMWorkspacePanelIntentResult.APPLIED : SFMWorkspacePanelIntentResult.UNAVAILABLE,
                        existing,
                        true
                );
            }
        }
        SFMWorkspacePanelMetadata previewMetadata = presentationIdentity
                .map(identity -> SFMWorkspacePanelMetadata.explorerPreview(explorerId, identity))
                .orElseGet(() -> SFMWorkspacePanelMetadata.explorerPreview(explorerId));
        SFMWorkspacePanelIntentResult outcome;
        boolean reused = !reusable.isEmpty();
        if (reused) {
            outcome = workspace.openIntoSlot(
                    reusable.get(0),
                    documentPanel,
                    previewMetadata,
                    reopenRecipe
            );
        } else {
            outcome = workspace.openToSide(
                    explorerPanelId,
                    SFMWorkspaceSide.RIGHT,
                    documentPanel,
                    previewMetadata,
                    reopenRecipe
            );
        }
        if (outcome != SFMWorkspacePanelIntentResult.APPLIED) {
            return new Result(outcome, null, reused);
        }

        SFMWorkspacePanelId opened = workspace.focusedPanelId();
        if (presentationIdentity.isEmpty()) {
            // Rolling previews retain the original replacement policy. Typed
            // presentations instead remain as stable tabs in this slot.
            for (SFMWorkspacePanelId old : reusable) {
                if (!old.equals(opened) && workspace.containsPanel(old)) workspace.closePanel(old);
            }
        }
        if (mode == Mode.PREVIEW) workspace.focusPanel(explorerPanelId);
        else workspace.focusPanel(opened);
        return new Result(outcome, opened, reused);
    }

    private record MultiplexerWorkspace(SFMScreenMultiplexer delegate) implements Workspace {
        private MultiplexerWorkspace {
            Objects.requireNonNull(delegate, "delegate");
        }

        @Override public boolean containsPanel(SFMWorkspacePanelId panelId) {
            return delegate.containsPanel(panelId);
        }

        @Override public SFMWorkspacePanelIntentResult openToSide(
                SFMWorkspacePanelId source,
                SFMWorkspaceSide side,
                SFMScreenPanel panel,
                SFMWorkspacePanelMetadata metadata,
                @Nullable SFMPanelReopenRecipe reopenRecipe
        ) {
{% if features.workspace_panel_reopening %}
            return delegate.openToSide(source, side, panel, metadata, reopenRecipe);
{% else %}
            return delegate.openToSide(source, side, panel, metadata);
{% endif %}
        }

        @Override public SFMWorkspacePanelIntentResult openIntoSlot(
                SFMWorkspacePanelId slot,
                SFMScreenPanel panel,
                SFMWorkspacePanelMetadata metadata,
                @Nullable SFMPanelReopenRecipe reopenRecipe
        ) {
{% if features.workspace_panel_reopening %}
            return delegate.openIntoSlot(slot, panel, metadata, reopenRecipe);
{% else %}
            return delegate.openIntoSlot(slot, panel, metadata);
{% endif %}
        }

        @Override public SFMWorkspacePanelIntentResult closePanel(SFMWorkspacePanelId panelId) {
            return delegate.closePanel(panelId);
        }

        @Override public boolean focusPanel(SFMWorkspacePanelId panelId) {
            return delegate.focusPanel(panelId);
        }

        @Override public SFMWorkspacePanelId focusedPanelId() {
            return delegate.focusedPanelId();
        }

        @Override public List<SFMWorkspacePanelId> panelIds() {
            return delegate.panelIds();
        }

        @Override public @Nullable SFMWorkspacePanelMetadata panelMetadata(SFMWorkspacePanelId panelId) {
            return delegate.panelMetadata(panelId);
        }

        @Override public @Nullable SFMScreenPanel panelInstance(SFMWorkspacePanelId panelId) {
            return delegate.panelInstance(panelId);
        }
    }
{% endif %}
}
