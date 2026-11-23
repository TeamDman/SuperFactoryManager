{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.client_control_cli or features.explorer_compaction or features.explorer_navigation or features.explorer_search or features.file_explorer or features.java_symbols or features.registry_explorer or features.release_review or features.selection_history or features.workspace_counterfactuals or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.explorer;

import java.util.Objects;

/** Reserved typed pane identity; live resolution waits for the X-10 layout cutover. */
public record SFMPaneId(String value) implements SFMStableEntityId {
    public SFMPaneId {
        Objects.requireNonNull(value, "value");
        SFMCanonicalText.requireValidUnicode(value, "selector.invalid-pane-id");
        if (value.isEmpty()) throw new IllegalArgumentException("Pane id must not be empty");
    }

    @Override
    public String toString() {
        return value;
    }
}
