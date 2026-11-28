{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.dev_119 or features.dev_explorer_editor or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.explorer;

import java.util.Objects;

/** Stable identity of one versioned selection entity. */
public record SFMSelectionId(String value) implements SFMStableEntityId {
    public SFMSelectionId {
        Objects.requireNonNull(value, "value");
        SFMCanonicalText.requireValidUnicode(value, "selector.invalid-selection-id");
        if (value.isEmpty()) {
            throw new IllegalArgumentException("Selection id must not be empty");
        }
    }

    @Override
    public String toString() {
        return value;
    }
}
