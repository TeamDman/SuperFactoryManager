{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.client_actions or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.file_explorer or features.java_symbols or features.release_review or features.workspace_counterfactuals or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.action;

{% if features.inspection_workspace or features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening %}
import ca.teamdman.sfm.SFM;
{% endif %}
{% if features.inspection_workspace or features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening %}
import ca.teamdman.sfm.client.explorer.SFMExplorerRuntime;
{% endif %}
import ca.teamdman.sfm.client.explorer.SFMPath;
import ca.teamdman.sfm.client.explorer.SFMPathExpression;
{% if features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening and features.workspace_counterfactuals %}
import ca.teamdman.sfm.client.history.workspace.SFMWorkspaceCounterfactualRuntime;
{% endif %}
{% if features.inspection_workspace or features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening %}
import ca.teamdman.sfm.client.registry.SFMTextEditors;
{% endif %}
{% if features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening and features.release_review %}
import ca.teamdman.sfm.client.review.release_review.SFMReleaseReviewExplorerRuntime;
{% endif %}
{% if features.inspection_workspace or features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening %}
import ca.teamdman.sfm.client.screen.explorer.SFMExplorerPanel;
{% endif %}
{% if features.inspection_workspace or features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening %}
import ca.teamdman.sfm.client.screen.explorer.SFMExplorerPreviewPlacement;
{% endif %}
{% if features.inspection_workspace or features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening %}
import ca.teamdman.sfm.client.screen.workspace.SFMScreenMultiplexer;
{% endif %}
{% if features.workspace_panels %}
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspacePanelId;
{% endif %}
{% if features.inspection_workspace or features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening %}
import ca.teamdman.sfm.client.text_editor.SFMTextDocumentSource;
{% endif %}
{% if features.inspection_workspace or features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening %}
import ca.teamdman.sfm.client.text_editor.SFMTextEditorPanelRecipe;
{% endif %}
{% if features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening and features.java_symbols %}
import ca.teamdman.sfm.client.symbol.SFMDefinitionNavigation;
import ca.teamdman.sfm.client.symbol.SFMDefinitionResult;
{% endif %}
{% if features.java_symbols %}
import ca.teamdman.sfm.client.symbol.SFMSymbolReferenceResultRepository;
{% endif %}
import com.mojang.brigadier.builder.LiteralArgumentBuilder;
import com.mojang.brigadier.builder.RequiredArgumentBuilder;
import com.mojang.brigadier.context.CommandContext;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import com.mojang.brigadier.exceptions.SimpleCommandExceptionType;
import net.minecraft.network.chat.Component;
{% if features.inspection_workspace or features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening %}
import net.minecraft.resources.ResourceLocation;
{% endif %}

import java.nio.file.Path;
import java.util.Comparator;
import java.util.Objects;
import java.util.Optional;

/** Opens one already-authorized concrete file through the shared panel/editor seam. */
public final class SFMPathOpenAction implements SFMClientAction<SFMClientActionContext> {
    @Override
    public Component title() {
        return Component.literal("Open addressed path");
    }

    @Override
    public Component description() {
        return Component.literal("Open resolver-authorized text without granting or writing host files");
    }

    @Override
    public SFMClientActionRequirement<SFMClientActionContext> requirement() {
{% if features.inspection_workspace or features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening %}
        return context -> context.originatingHostIsCurrent().getAsBoolean()
                ? SFMClientActionAvailability.available(context)
                : SFMClientActionAvailability.unavailable(
                        SFMClientActionContext.ORIGINATING_HOST_CHANGED.getComponent()
                );
{% else %}
        return context -> SFMClientActionAvailability.unavailable(Component.literal(
                "Addressed path opening requires Canvas document panels and workspace panel actions/reopening"));
{% endif %}
    }

{% if features.inspection_workspace or features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening %}
    @Override
    public void configureCommandNode(LiteralArgumentBuilder<SFMClientActionSource> node) {
        RequiredArgumentBuilder<SFMClientActionSource, String> path = RequiredArgumentBuilder
                .<SFMClientActionSource, String>argument("concrete_path", SFMCanonicalTokenArgument.token())
                .executes(context -> invokeOpen(context, SFMExplorerPreviewPlacement.Mode.FOCUS_PREVIEW));
        path.then(LiteralArgumentBuilder.<SFMClientActionSource>literal("preview")
                .executes(context -> invokeOpen(context, SFMExplorerPreviewPlacement.Mode.PREVIEW)));
        path.then(LiteralArgumentBuilder.<SFMClientActionSource>literal("focus")
                .executes(context -> invokeOpen(context, SFMExplorerPreviewPlacement.Mode.FOCUS_PREVIEW)));
        path.then(LiteralArgumentBuilder.<SFMClientActionSource>literal("adjacent")
                .executes(context -> invokeOpen(context, SFMExplorerPreviewPlacement.Mode.ADJACENT)));
        node.then(path);
    }
{% endif %}

    @Override
    public int execute(SFMClientActionContext target, CommandContext<SFMClientActionSource> context)
            throws CommandSyntaxException {
        throw new SimpleCommandExceptionType(Component.literal("Provide one concrete resolver path")).create();
    }

{% if features.inspection_workspace or features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening %}
    private int invokeOpen(
            CommandContext<SFMClientActionSource> commandContext,
            SFMExplorerPreviewPlacement.Mode mode
    ) throws CommandSyntaxException {
        try {
            SFMPath path = concretePath(SFMCanonicalTokenArgument.get(commandContext, "concrete_path"));
{% if features.java_symbols %}
            if (path.scheme().equals(SFMSymbolReferenceResultRepository.SCHEME)) {
                return openReferenceLeaf(commandContext, path);
            }
{% endif %}
{% if features.workspace_counterfactuals %}
            if (path.scheme().equals(SFMWorkspaceCounterfactualRuntime.PATH_SCHEME)) {
                int opened = SFMWorkspaceCounterfactualRuntime.get().openDocument(
                        commandContext.getSource().context(),
                        path,
                        mode
                );
                commandContext.getSource().sendFeedback(ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.pathMessage(
                        "Opening ", path, ""
                ));
                return opened;
            }
{% endif %}
{% if features.release_review %}
            if (path.scheme().equals(SFMReleaseReviewExplorerRuntime.PATH_SCHEME)) {
                int opened = SFMReleaseReviewExplorerRuntime.get().openDocument(
                        commandContext.getSource().context(),
                        path,
                        mode
                );
                commandContext.getSource().sendFeedback(ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.pathMessage(
                        "Opening review source ", path, ""
                ));
                return opened;
            }
{% endif %}
            SFMClientActionContext actionContext = commandContext.getSource().context();
            SFMScreenMultiplexer workspace = actionContext.originatingHost() instanceof SFMScreenMultiplexer value
                    ? value : null;
            SFMWorkspacePanelId sourcePanelId = actionContext.originatingPanelId();
            SFMExplorerPanel sourceExplorer = workspace != null && sourcePanelId != null
                    && workspace.panelInstance(sourcePanelId) instanceof SFMExplorerPanel explorer
                    ? explorer : null;
            SFMExplorerRuntime runtime = SFMExplorerRuntime.get();
            if (!runtime.supportsTextRead(path.scheme()))
                throw new IllegalArgumentException("This resolver does not support text reads: " + path.scheme());
            if (path.kind() != SFMPath.Kind.FILE && sourceExplorer == null)
                throw new IllegalArgumentException("Contributed text paths require their originating Explorer root");
            SFMPath authorizedRoot = sourceExplorer == null
                    ? runtime.authorizedFilesystemRootFor(path).orElseThrow(() -> new IllegalArgumentException(
                            "Path is outside every explicit explorer root: " + path.canonical()
                    ))
                    : deepestContainingRoot(sourceExplorer.sessionSnapshot(), path).orElseThrow(() ->
                            new IllegalArgumentException(
                                    "Path is outside the captured explorer location: " + path.canonical()
                            ));

            ResourceLocation editorId = SFMTextEditors.V3.getId().orElseThrow().location();
            String title = path.segments().isEmpty()
                    ? path.canonical()
                    : path.segments().get(path.segments().size() - 1);
            if (sourceExplorer != null && path.kind() != SFMPath.Kind.FILE)
                title = sourceExplorer.publishedLabel(path).orElse(title);
            SFMTextEditorPanelRecipe recipe = new SFMTextEditorPanelRecipe(
                    ca.teamdman.sfm.common.util.SFMResourceLocation.fromNamespaceAndPath(SFM.MOD_ID, "text_editor"),
                    editorId,
                    new SFMTextDocumentSource.PathAddress(path, authorizedRoot),
                    true,
                    title
            );
            var panel = recipe.reopen();
            int opened;
            if (workspace != null && sourcePanelId != null && sourceExplorer != null) {
                SFMExplorerPreviewPlacement.Result result = SFMExplorerPreviewPlacement.place(
                        workspace,
                        sourcePanelId,
                        sourceExplorer.explorerId().value(),
                        mode,
                        panel,
{% if features.workspace_panel_reopening %}
                        recipe
{% else %}
                        null
{% endif %}
                );
                opened = result.applied() ? 1 : 0;
            } else {
                OpenPanelAction.Direction direction = mode == SFMExplorerPreviewPlacement.Mode.ADJACENT
                        ? OpenPanelAction.Direction.RIGHT
                        : OpenPanelAction.Direction.FOCUSED;
{% if features.workspace_panel_reopening %}
                opened = OpenPanelAction.openPanel(actionContext, panel, direction, recipe);
{% else %}
                opened = OpenPanelAction.openPanel(actionContext, panel, direction);
{% endif %}
            }
            if (opened == 0) {
                throw new IllegalStateException("The addressed document could not be placed in the panel workspace");
            }
{% if features.inspection_workspace %}
            commandContext.getSource().sendFeedback(Component.literal("Opening " + path.canonical()));
{% else %}
            commandContext.getSource().sendFeedback(ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.pathMessage(
                    "Opening ", path, ""
            ));
{% endif %}
            return opened;
        } catch (RuntimeException failure) {
            throw new SimpleCommandExceptionType(Component.literal(
                    failure.getMessage() == null ? failure.getClass().getSimpleName() : failure.getMessage()
            )).create();
        }
    }
{% endif %}

{% if features.canvas_text_editor and features.editor_document_panels and features.workspace_panel_actions and features.workspace_panel_reopening and features.java_symbols %}
    private int openReferenceLeaf(
            CommandContext<SFMClientActionSource> commandContext,
            SFMPath path
    ) throws CommandSyntaxException {
        SFMExplorerRuntime.ReferenceLeafNavigation navigation = SFMExplorerRuntime.get()
                .referenceLeafNavigation(path)
                .orElseThrow(() -> new SimpleCommandExceptionType(Component.literal(
                        "The reference result is stale or this row is informational"
                )).create());
        SFMClientActionContext actionContext = commandContext.getSource().context();
        if (actionContext.originatingHost() != navigation.workspace()
                || !actionContext.originatingHostIsCurrent().getAsBoolean()) {
            throw new SimpleCommandExceptionType(Component.literal(
                    "The workspace that owns this reference result is no longer available"
            )).create();
        }
        SFMWorkspacePanelId invokingPanelId = actionContext.originatingPanelId();
        boolean invokingExplorerOwnsResult = invokingPanelId != null
                && navigation.workspace().containsPanel(invokingPanelId)
                && navigation.workspace().panelInstance(invokingPanelId) instanceof SFMExplorerPanel explorer
                && explorer.sessionSnapshot().roots().contains(referenceRoot(path));
        SFMWorkspacePanelId navigationPanelId = chooseReferenceNavigationPanel(
                navigation.workspace().containsPanel(navigation.sourcePanelId()),
                navigation.sourcePanelId(),
                invokingExplorerOwnsResult,
                invokingPanelId
        ).orElseThrow(() -> new SimpleCommandExceptionType(Component.literal(
                "Neither the originating editor nor this result explorer can host the reference target"
        )).create());
        var leaf = navigation.leaf();
        SFMDefinitionResult.Definition synthetic = new SFMDefinitionResult.Definition(
                leaf.usage().target(),
                leaf.sourceSpan(),
                leaf.sourceSpan(),
                leaf.usage().confidence()
        );
        SFMDefinitionNavigation.Result result = SFMDefinitionNavigation.open(
                navigation.workspace(),
                navigationPanelId,
                leaf.serverHello(),
                synthetic
        );
        commandContext.getSource().sendFeedback(Component.literal(result.message()));
        if (!result.applied()) {
            throw new SimpleCommandExceptionType(Component.literal(result.message())).create();
        }
        return 1;
    }
{% endif %}

{% if features.workspace_panels %}
    static Optional<SFMWorkspacePanelId> chooseReferenceNavigationPanel(
            boolean sourcePanelAvailable,
            SFMWorkspacePanelId sourcePanelId,
            boolean invokingExplorerOwnsResult,
            SFMWorkspacePanelId invokingPanelId
    ) {
        Objects.requireNonNull(sourcePanelId, "sourcePanelId");
        if (sourcePanelAvailable) return Optional.of(sourcePanelId);
        if (invokingExplorerOwnsResult && invokingPanelId != null) return Optional.of(invokingPanelId);
        return Optional.empty();
    }
{% endif %}

{% if features.java_symbols %}
    private static SFMPath referenceRoot(SFMPath path) {
        return SFMSymbolReferenceResultRepository.rootPath(
                new SFMSymbolReferenceResultRepository.ResultId(path.authority())
        );
    }
{% endif %}

    private static SFMPath concretePath(String canonical) {
        SFMPathExpression expression = SFMPathExpression.parse(canonical);
        if (!(expression instanceof SFMPathExpression.Literal literal)) {
            throw new IllegalArgumentException("Path opening requires one concrete path, not a set expression");
        }
        return literal.path();
    }

    private static Optional<SFMPath> deepestContainingRoot(
            ca.teamdman.sfm.client.explorer.lazy.SFMExplorerSession.Snapshot snapshot,
            SFMPath path
    ) {
        return deepestContainingRoot(snapshot.roots(), path);
    }

    static Optional<SFMPath> deepestContainingRoot(java.util.Collection<SFMPath> roots, SFMPath path) {
        if (path.kind() != SFMPath.Kind.FILE) {
            return roots.stream().filter(root -> root.kind() == path.kind()
                            && root.scheme().equals(path.scheme()) && root.authority().equals(path.authority())
                            && root.revision().equals(path.revision())
                            && root.segments().size() <= path.segments().size()
                            && path.segments().subList(0, root.segments().size()).equals(root.segments()))
                    .max(Comparator.comparingInt(root -> root.segments().size()));
        }
        Path nativePath = path.toNativePath().toAbsolutePath().normalize();
        return roots.stream()
                .filter(root -> root.kind() == SFMPath.Kind.FILE)
                .filter(root -> nativePath.startsWith(root.toNativePath().toAbsolutePath().normalize()))
                .max(Comparator.comparingInt(root -> root.toNativePath().getNameCount()));
    }

}
