{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.dev_119 or features.dev_explorer_editor or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.explorer;

import java.util.Objects;

/** One parent/child relation row; hierarchy is not nested object ownership. */
public record SFMChildEdge(SFMPath parent, SFMPath child) implements Comparable<SFMChildEdge> {
    public SFMChildEdge {
        Objects.requireNonNull(parent, "parent");
        Objects.requireNonNull(child, "child");
        if (parent.equals(child)) throw new IllegalArgumentException("A path cannot be its own child");
    }

    @Override
    public int compareTo(SFMChildEdge other) {
        int parentComparison = parent.compareTo(other.parent);
        return parentComparison != 0 ? parentComparison : child.compareTo(other.child);
    }
}
