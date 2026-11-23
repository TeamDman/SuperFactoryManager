{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.workspace_toast_actions %}
package ca.teamdman.sfm.client.action;

import ca.teamdman.sfm.client.screen.workspace.SFMScreenMultiplexer;
import ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastQueue;
import com.mojang.brigadier.arguments.LongArgumentType;
import com.mojang.brigadier.builder.LiteralArgumentBuilder;
import com.mojang.brigadier.builder.RequiredArgumentBuilder;
import com.mojang.brigadier.context.CommandContext;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import com.mojang.brigadier.exceptions.SimpleCommandExceptionType;
import net.minecraft.network.chat.Component;

/** Exact-id semantic operations shared by toast pointer and palette input. */
public final class SFMToastAction implements SFMClientAction<SFMScreenMultiplexer> {
    public enum Operation {
{% if features.workspace_notifications %}
        COPY,
        COPY_DETAILS,
{% endif %}
        STOP_TIMER,
        RESUME_TIMER,
        DISMISS
    }

    private static final SimpleCommandExceptionType STALE = new SimpleCommandExceptionType(
            Component.literal("That workspace toast is stale or no longer available"));

    private final Operation operation;

    public SFMToastAction(Operation operation) {
        this.operation = operation;
    }

    @Override
    public Component title() {
        return Component.literal(switch (operation) {
{% if features.workspace_notifications %}
            case COPY -> "Copy toast text";
            case COPY_DETAILS -> "Copy complete notification details";
{% endif %}
            case STOP_TIMER -> "Stop Timer Forever";
            case RESUME_TIMER -> "Resume Timer";
            case DISMISS -> "Dismiss";
        });
    }

    @Override
    public Component description() {
        return Component.literal(switch (operation) {
{% if features.workspace_notifications %}
            case COPY -> "Copy the exact addressed notification to the clipboard";
            case COPY_DETAILS -> "Copy the diagnostic payload associated with this exact notification";
{% endif %}
            case STOP_TIMER -> "Pause this notification without resetting its remaining lifetime";
            case RESUME_TIMER -> "Continue this notification from its previously remaining lifetime";
            case DISMISS -> "Immediately remove only this notification";
        });
    }

    @Override
    public SFMClientActionRequirement<SFMScreenMultiplexer> requirement() {
        return context -> context.requireOriginatingHost(
                SFMScreenMultiplexer.class,
                Component.literal("A live SFM workspace is required for toast actions")
        );
    }

    @Override
    public void configureCommandNode(LiteralArgumentBuilder<SFMClientActionSource> node) {
        node.then(RequiredArgumentBuilder.<SFMClientActionSource, Long>argument(
                        "toast-id", LongArgumentType.longArg(1))
                .suggests((context, builder) -> {
                    Object host = context.getSource().context().originatingHost();
                    if (host instanceof SFMScreenMultiplexer workspace) {
                        workspace.activeWorkspaceToastIds().forEach(id -> builder.suggest(id.commandArgument()));
                    }
                    return builder.buildFuture();
                })
                .executes(this::invoke));
    }

    @Override
    public int execute(
            SFMScreenMultiplexer workspace,
            CommandContext<SFMClientActionSource> context
    ) throws CommandSyntaxException {
        SFMWorkspaceToastQueue.ToastId id = new SFMWorkspaceToastQueue.ToastId(
                LongArgumentType.getLong(context, "toast-id"));
        boolean available = switch (operation) {
{% if features.workspace_notifications %}
            case COPY -> workspace.copyWorkspaceToast(id);
            case COPY_DETAILS -> workspace.copyWorkspaceToastDetails(id);
{% endif %}
            case STOP_TIMER -> isAvailable(workspace.stopWorkspaceToastTimer(id));
            case RESUME_TIMER -> isAvailable(workspace.resumeWorkspaceToastTimer(id));
            case DISMISS -> workspace.dismissWorkspaceToast(id)
                    == SFMWorkspaceToastQueue.MutationResult.APPLIED;
        };
        if (!available) {
{% if features.workspace_notifications %}
            if (operation == Operation.COPY || operation == Operation.COPY_DETAILS) throw new SimpleCommandExceptionType(
                    Component.literal("Clipboard unavailable or the notification expired")).create();
{% endif %}
            throw STALE.create();
        }
        context.getSource().sendFeedback(Component.literal(switch (operation) {
{% if features.workspace_notifications %}
            case COPY -> "Copied notification " + id.value() + " to the clipboard";
            case COPY_DETAILS -> "Copied details for notification " + id.value() + " to the clipboard";
{% endif %}
            case STOP_TIMER -> "Stopped timer for toast " + id.value();
            case RESUME_TIMER -> "Resumed timer for toast " + id.value();
            case DISMISS -> "Dismissed toast " + id.value();
        }));
        return 1;
    }

    private static boolean isAvailable(SFMWorkspaceToastQueue.MutationResult result) {
        return result == SFMWorkspaceToastQueue.MutationResult.APPLIED
                || result == SFMWorkspaceToastQueue.MutationResult.UNCHANGED;
    }
}
