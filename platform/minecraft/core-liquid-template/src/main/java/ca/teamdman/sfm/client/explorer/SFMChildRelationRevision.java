{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.client_control_cli or features.explorer_compaction or features.explorer_navigation or features.explorer_search or features.file_explorer or features.java_symbols or features.registry_explorer or features.release_review or features.workspace_counterfactuals or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.explorer;

import java.util.Collections;
import java.util.Set;
import java.util.TreeSet;

/** Immutable published parent/child relation revision. */
public record SFMChildRelationRevision(long id, Set<SFMChildEdge> edges) {
    public SFMChildRelationRevision {
        if (id < 0) throw new IllegalArgumentException("Revision id must not be negative");
        edges = Collections.unmodifiableSet(new TreeSet<>(edges));
    }

    public Set<SFMPath> childrenOf(SFMPath parent) {
        TreeSet<SFMPath> answer = new TreeSet<>();
        for (SFMChildEdge edge : edges) {
            if (edge.parent().equals(parent)) answer.add(edge.child());
        }
        return Collections.unmodifiableSet(answer);
    }
}
