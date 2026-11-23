{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.client_actions or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.workspace_panels or targets.mc_1_21_1 %}
{% project_file_if features.workspace_lifecycle or features.workspace_notifications or features.workspace_panel_actions or targets.mc_1_21_1 %}
{% project_file_if features.workspace_focus_tracking or features.workspace_notifications or features.workspace_panel_actions or features.workspace_panel_reopening or targets.mc_1_21_1 %}
{% project_file_if features.workspace_focus_tracking or features.workspace_panel_actions or features.workspace_panel_reopening or features.workspace_toast_path_actions or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.action;

{% if features.typed_command_palette or features.inspection_workspace %}
import ca.teamdman.sfm.client.screen.SFMCommandPaletteScreen;
{% endif %}
import ca.teamdman.sfm.client.screen.workspace.SFMScreenMultiplexer;
import ca.teamdman.sfm.client.screen.workspace.SFMScreenPanel;
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspacePanelId;
import net.minecraft.client.Minecraft;

/** Exact host/panel ownership for a callback that outlives the transient command palette. */
public record SFMClientActionContinuation(Object host, SFMWorkspacePanelId panelId, SFMScreenPanel panel) {
    public static SFMClientActionContinuation capture(SFMClientActionContext context) {
        var id = context.originatingPanelId();
        var panel = context.originatingHost() instanceof SFMScreenMultiplexer workspace && id != null
                ? workspace.panelInstance(id) : null;
        return new SFMClientActionContinuation(context.originatingHost(), id, panel);
    }

    public boolean isCurrent() {
        Object active = Minecraft.getInstance().screen;
{% if features.typed_command_palette or features.inspection_workspace %}
        for (int depth = 0; depth < 16; depth++) {
            Object parent;
            if (active instanceof SFMCommandPaletteScreen palette) {
                parent = palette.originatingActionContext().originatingHost();
{% if features.inspection_workspace %}
            } else if (active instanceof ca.teamdman.sfm.client.screen.SFMInspectionChoiceScreen choices) {
                parent = choices.originatingActionContext().originatingHost();
{% endif %}
            } else break;
            if (parent == active) return false;
            active = parent;
        }
{% endif %}
        return matches(active);
    }

    /** Pure identity check; moving focus does not revoke a still-live captured panel. */
    public boolean matches(Object activeHost) {
        return activeHost == host && !(host instanceof SFMScreenMultiplexer closing && closing.isClosing()) && (panelId == null
                || host instanceof SFMScreenMultiplexer workspace
                && panel != null && workspace.panelInstance(panelId) == panel);
    }

    public SFMClientActionContext context() {
        return new SFMClientActionContext(host, this::isCurrent, panelId);
    }
}
