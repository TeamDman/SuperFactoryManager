{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.document_history or features.single_line_input or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.history;

{% if features.workspace_panels %}
import ca.teamdman.sfm.client.screen.workspace.SFMScreenMultiplexer;
{% endif %}
import net.minecraft.client.gui.screens.Screen;

import java.util.Optional;

/** Resolves the one temporal document that owns a screen input event. */
public final class SFMDocumentHistoryInputRouting {
    private SFMDocumentHistoryInputRouting() {
    }

    public static Optional<SFMDocumentHistoryInputTarget> resolve(Screen screen) {
        if (screen instanceof SFMDocumentHistoryInputTarget direct) return Optional.of(direct);
{% if features.workspace_panels %}
        if (screen instanceof SFMScreenMultiplexer workspace
                && workspace.focusedPanelInstance() instanceof SFMDocumentHistoryInputTarget focused) {
            return Optional.of(focused);
        }
{% endif %}
        return Optional.empty();
    }
}
