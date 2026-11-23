{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.workspace_panels or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.workspace;

import java.util.Objects;

/** Stable identity for one panel slot/stack, independent from its active content. */
public record SFMWorkspaceStackId(String value) {
    public SFMWorkspaceStackId {
        Objects.requireNonNull(value, "value");
        if (value.isBlank()) throw new IllegalArgumentException("Stack id must not be blank");
    }

    @Override
    public String toString() {
        return value;
    }
}
