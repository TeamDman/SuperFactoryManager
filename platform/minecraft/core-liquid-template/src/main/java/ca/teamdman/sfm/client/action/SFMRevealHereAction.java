{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.workspace_panel_actions %}
{% project_file_if features.explorer_navigation or features.release_review %}
package ca.teamdman.sfm.client.action;

import ca.teamdman.sfm.client.explorer.SFMPath;
import ca.teamdman.sfm.client.explorer.SFMPathHierarchy;
{% if features.release_review and features.editor_documents %}
import ca.teamdman.sfm.client.review.release_review.SFMReleaseReviewExplorerRuntime;
{% endif %}
import ca.teamdman.sfm.client.screen.explorer.SFMExplorerPanel;
{% if features.workspace_focus_tracking and features.editor_document_panels %}
import ca.teamdman.sfm.client.screen.text_editor.SFMTextDocumentPanelState;
{% endif %}
import ca.teamdman.sfm.client.screen.workspace.SFMScreenMultiplexer;
import ca.teamdman.sfm.client.screen.workspace.SFMScreenPanel;
{% if features.release_review %}
{% if features.workspace_panel_metadata or features.workspace_widget_hosts or features.workspace_panel_measurement or features.screen_diagnostics %}
import ca.teamdman.sfm.client.screen.workspace.SFMScreenPanelBounds;
{% endif %}
{% endif %}
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspacePanelId;
{% if features.editor_documents %}
import ca.teamdman.sfm.client.text_editor.SFMTextDocumentSnapshot;
{% endif %}
import com.mojang.brigadier.context.CommandContext;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import com.mojang.brigadier.exceptions.SimpleCommandExceptionType;
import net.minecraft.ChatFormatting;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceLocation;

import java.util.Objects;
import java.util.Optional;
import java.util.Set;
import java.util.TreeSet;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import java.util.function.Consumer;

/** Reveals the most recently focused addressed document in one exact explorer. */
public final class SFMRevealHereAction implements SFMClientAction<SFMRevealHereAction.Target> {
    public static final ResourceLocation ID = new ResourceLocation("sfm", "explorer/reveal/here");

    record Target(
            SFMClientActionContext actionContext,
            SFMScreenMultiplexer workspace,
            SFMWorkspacePanelId explorerPanelId,
            SFMExplorerPanel explorer,
            SFMWorkspacePanelId documentPanelId,
            SFMScreenPanel documentPanel,
{% if features.editor_documents %}
            SFMTextDocumentSnapshot documentSnapshot,
{% endif %}
            Optional<SFMPath> directContainingRoot,
            Set<SFMPath> representedReviewRoots
    ) {
        Target {
            Objects.requireNonNull(actionContext, "actionContext");
            Objects.requireNonNull(workspace, "workspace");
            Objects.requireNonNull(explorerPanelId, "explorerPanelId");
            Objects.requireNonNull(explorer, "explorer");
            Objects.requireNonNull(documentPanelId, "documentPanelId");
            Objects.requireNonNull(documentPanel, "documentPanel");
{% if features.editor_documents %}
            Objects.requireNonNull(documentSnapshot, "documentSnapshot");
{% endif %}
            directContainingRoot = Objects.requireNonNull(directContainingRoot, "directContainingRoot");
            representedReviewRoots = Set.copyOf(Objects.requireNonNull(
                    representedReviewRoots, "representedReviewRoots"));
        }

        boolean stillCurrent() {
            return actionContext.originatingHostIsCurrent().getAsBoolean()
                    && workspace.panelInstance(explorerPanelId) == explorer
                    && workspace.panelInstance(documentPanelId) == documentPanel;
        }
    }

    @Override
    public Component title() {
        return Component.literal("Reveal recent document here");
    }

    @Override
    public Component description() {
        return Component.literal(
                "Reveal the most recently focused addressed document in this exact Explorer"
        );
    }

    @Override
    public SFMClientActionRequirement<Target> requirement() {
        return context -> capture(context);
    }

    static SFMClientActionAvailability<Target> capture(SFMClientActionContext context) {
        if (!context.originatingHostIsCurrent().getAsBoolean()) {
            return SFMClientActionAvailability.unavailable(
                    SFMClientActionContext.ORIGINATING_HOST_CHANGED.getComponent()
            );
        }
{% if features.workspace_focus_tracking and features.editor_document_panels %}
        if (!(context.originatingHost() instanceof SFMScreenMultiplexer workspace)
                || context.originatingPanelId() == null
                || !(workspace.panelInstance(context.originatingPanelId()) instanceof SFMExplorerPanel explorer)) {
            return SFMClientActionAvailability.unavailable(Component.literal(
                    "Invoke this action from the target Explorer"
            ));
        }

        var recent = workspace.mostRecentlyFocusedPanel(
                panel -> panel instanceof SFMTextDocumentPanelState,
                context.originatingPanelId()
        ).orElse(null);
        if (recent == null || !(recent.panel() instanceof SFMTextDocumentPanelState documentState)) {
            return SFMClientActionAvailability.unavailable(Component.literal(
                    "No recently focused addressed document is available"
            ));
        }
        SFMTextDocumentSnapshot snapshot = documentState.documentSnapshot().orElse(null);
        if (snapshot == null || !snapshot.ready()) {
            return SFMClientActionAvailability.unavailable(Component.literal(
                    "The most recently focused document has not finished loading"
            ));
        }
        SFMPath path = snapshot.path().orElse(null);
        if (path == null || snapshot.authorizedRoot().isEmpty()) {
            return SFMClientActionAvailability.unavailable(Component.literal(
                    "The most recently focused document has no resolver-issued path"
            ));
        }
        SFMPath containingRoot = SFMPathHierarchy.deepestContainingRoot(
                explorer.sessionSnapshot().roots(),
                path
        ).orElse(null);
        TreeSet<SFMPath> reviewRoots = new TreeSet<>(explorer.sessionSnapshot().roots());
{% if features.release_review %}
{% if features.workspace_panel_metadata or features.workspace_widget_hosts or features.workspace_panel_measurement or features.screen_diagnostics %}
        SFMScreenPanelBounds explorerBounds = workspace.panelContentBounds(context.originatingPanelId());
        if (explorerBounds != null) {
            TreeSet<SFMPath> representedPaths = new TreeSet<>();
            explorer.model().state(explorerBounds).projection().rows().forEach(row ->
                    row.segments().forEach(segment -> representedPaths.add(segment.path())));
            reviewRoots.addAll(SFMReleaseReviewExplorerRuntime.get().lensRootsContaining(representedPaths));
        }
{% endif %}
{% endif %}
{% if features.release_review %}
        if (containingRoot == null && !SFMReleaseReviewExplorerRuntime.get().hasLensRoot(reviewRoots)) {
{% else %}
        if (containingRoot == null) {
{% endif %}
            return SFMClientActionAvailability.unavailable(Component.literal(
                    "This Explorer is not authorized to reveal " + path.canonical()
            ));
        }
        return SFMClientActionAvailability.available(new Target(
                context,
                workspace,
                context.originatingPanelId(),
                explorer,
                recent.id(),
                recent.panel(),
                snapshot,
                Optional.ofNullable(containingRoot),
                reviewRoots
        ));
{% else %}
        return SFMClientActionAvailability.unavailable(Component.literal(
                "Recent document reveal requires workspace_focus_tracking and editor_document_panels"
        ));
{% endif %}
    }

    /** Cheap visibility query; it never builds a release-review projection. */
    public static boolean isControlVisible(SFMClientActionContext context) {
        return capture(Objects.requireNonNull(context, "context")).isAvailable();
    }

    /**
     * Executes the registered reveal behavior from its semantic panel control
     * without round-tripping through Brigadier's availability-filtered tree.
     */
    public static boolean invokeFromControl(
            SFMClientActionContext context,
            Consumer<Component> feedback
    ) {
        Objects.requireNonNull(context, "context");
        Objects.requireNonNull(feedback, "feedback");
        SFMClientActionAvailability<Target> availability = capture(context);
        if (!availability.isAvailable()) {
            feedback.accept(availability.unavailableReason().copy().withStyle(ChatFormatting.RED));
            return false;
        }
{% if features.editor_documents %}
        beginReveal(availability.target(), feedback);
        return true;
{% else %}
        feedback.accept(Component.literal(
                "Recent document reveal requires editor_documents"
        ).withStyle(ChatFormatting.RED));
        return false;
{% endif %}
    }

    @Override
    public int execute(Target target, CommandContext<SFMClientActionSource> context) throws CommandSyntaxException {
        if (!target.stillCurrent()) {
            throw new SimpleCommandExceptionType(Component.literal(
                    "Reveal target became stale before execution"
            )).create();
        }

{% if features.editor_documents %}
        beginReveal(target, context.getSource()::sendFeedback);
        return 1;
{% else %}
        throw new SimpleCommandExceptionType(Component.literal(
                "Recent document reveal requires editor_documents"
        )).create();
{% endif %}
    }

{% if features.editor_documents %}
    private static void beginReveal(Target target, Consumer<Component> feedback) {
        SFMPath sourcePath = target.documentSnapshot().path().orElseThrow();
{% if features.release_review %}
        CompletionStage<java.util.List<SFMReleaseReviewExplorerRuntime.RevealTarget>> resolution;
{% else %}
        CompletionStage<java.util.List<SFMPath>> resolution;
{% endif %}
        if (target.directContainingRoot().isPresent()) {
            resolution = CompletableFuture.completedFuture(java.util.List.of(
{% if features.release_review %}
                    new SFMReleaseReviewExplorerRuntime.RevealTarget(
                            target.directContainingRoot().orElseThrow(),
                            sourcePath
                    )
{% else %}
                    target.directContainingRoot().orElseThrow()
{% endif %}
            ));
        } else {
{% if features.release_review %}
            feedback.accept(Component.literal("Finding the exact review row for " + sourcePath.canonical()));
            resolution = SFMReleaseReviewExplorerRuntime.get().revealTargetsAsync(
                    target.representedReviewRoots(),
                    target.documentSnapshot()
            );
{% else %}
            feedback.accept(Component.literal(
                    "This Explorer is not authorized to reveal " + sourcePath.canonical()
            ).withStyle(ChatFormatting.RED));
            return;
{% endif %}
        }
        resolution.whenComplete((matches, resolutionFailure) -> {
            if (resolutionFailure != null) {
                feedback.accept(failure("Reveal target lookup failed", resolutionFailure));
                return;
            }
            if (!target.stillCurrent()) {
                feedback.accept(Component.literal(
                        "Reveal target became stale because the Explorer or document changed"
                ).withStyle(ChatFormatting.RED));
                return;
            }
            if (matches.isEmpty()) {
                feedback.accept(Component.literal(
                        "This Explorer has no exact row for " + sourcePath.canonical()
                ).withStyle(ChatFormatting.RED));
                return;
            }
            if (matches.size() > 1) {
                feedback.accept(Component.literal(
                        "More than one exact review row represents " + sourcePath.canonical()
                ).withStyle(ChatFormatting.RED));
                return;
            }
{% if features.release_review %}
            SFMReleaseReviewExplorerRuntime.RevealTarget resolved = matches.get(0);
{% else %}
            SFMPath resolved = matches.get(0);
{% endif %}
            CompletionStage<?> reveal;
            try {
                reveal = Objects.requireNonNull(
{% if features.release_review %}
                        target.explorer().revealPath(resolved.containingRoot(), resolved.explorerPath()),
{% else %}
                        target.explorer().revealPath(resolved, sourcePath),
{% endif %}
                        "reveal completion"
                );
            } catch (RuntimeException failure) {
                feedback.accept(failure("Reveal here failed", failure));
                return;
            }
            reveal.whenComplete((ignored, revealFailure) -> {
                if (revealFailure != null) {
                    feedback.accept(failure("Reveal here failed", revealFailure));
                    return;
                }
                feedback.accept(ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.pathMessage(
{% if features.release_review %}
                        "Revealed ", resolved.explorerPath(), " in this Explorer",
{% else %}
                        "Revealed ", sourcePath, " in this Explorer",
{% endif %}
                        sourcePath.segments().isEmpty() ? sourcePath.authority()
                                : sourcePath.segments().get(sourcePath.segments().size() - 1)
                ));
            });
        });
    }

{% endif %}
    private static Component failure(String prefix, Throwable failure) {
        return Component.literal(prefix + ": " + message(unwrap(failure))).withStyle(ChatFormatting.RED);
    }

    private static Throwable unwrap(Throwable failure) {
        Throwable answer = failure;
        while ((answer instanceof java.util.concurrent.CompletionException
                || answer instanceof java.util.concurrent.ExecutionException)
                && answer.getCause() != null) answer = answer.getCause();
        return answer;
    }

    private static String message(Throwable failure) {
        return failure.getMessage() == null || failure.getMessage().isBlank()
                ? failure.getClass().getSimpleName()
                : failure.getMessage();
    }
}
