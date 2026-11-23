{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.client_control_cli or features.explorer_compaction or features.explorer_navigation or features.explorer_search or features.file_explorer or features.java_symbols or features.registry_explorer or features.release_review or features.selection_history or features.workspace_counterfactuals or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.explorer;

import java.util.Collections;
import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.Set;
import java.util.TreeSet;

/** Immutable result of resolving a live or revision-pinned selection path. */
public record SFMSelectionPathResolution(
        SFMPath requestedPath,
        long repositoryGeneration,
        Completeness completeness,
        Optional<SFMSelectionId> selectionId,
        Optional<Long> revisionId,
        boolean pinned,
        Set<SFMPath> members,
        List<SFMSelectorResolution.Diagnostic> diagnostics
) {
    public enum Completeness {
        COMPLETE,
        MISSING,
        INVALID
    }

    public SFMSelectionPathResolution {
        Objects.requireNonNull(requestedPath, "requestedPath");
        if (repositoryGeneration < 0) {
            throw new IllegalArgumentException("Repository generation must not be negative");
        }
        Objects.requireNonNull(completeness, "completeness");
        Objects.requireNonNull(selectionId, "selectionId");
        Objects.requireNonNull(revisionId, "revisionId");
        Objects.requireNonNull(members, "members");
        Objects.requireNonNull(diagnostics, "diagnostics");
        members = Collections.unmodifiableSet(new TreeSet<>(members));
        diagnostics = List.copyOf(diagnostics);
    }

    public boolean complete() {
        return completeness == Completeness.COMPLETE;
    }
}
