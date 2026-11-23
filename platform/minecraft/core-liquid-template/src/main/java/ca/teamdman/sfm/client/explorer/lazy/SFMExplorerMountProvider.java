{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.client_control_cli or features.explorer_compaction or features.explorer_navigation or features.explorer_search or features.file_explorer or features.java_symbols or features.registry_explorer or features.release_review or features.workspace_counterfactuals or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.explorer.lazy;

import ca.teamdman.sfm.client.explorer.SFMPath;

import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.concurrent.CompletableFuture;

/**
 * Adds a lazily resolved child hierarchy to an otherwise ordinary resolver entry.
 *
 * <p>The backing entry keeps its own path, text-read behavior, and subject kind.
 * A mount contributes only the capability to expand that same entry into children,
 * which may belong to another registered resolver scheme.</p>
 */
public interface SFMExplorerMountProvider {
    record Page(
            List<SFMExplorerEntry> entries,
            Optional<String> continuation,
            List<String> diagnostics,
            int observedEntries
    ) {
        public Page {
            entries = List.copyOf(entries);
            Objects.requireNonNull(continuation, "continuation");
            diagnostics = List.copyOf(diagnostics);
            if (observedEntries < entries.size()) {
                throw new IllegalArgumentException("Observed count cannot be smaller than mounted entries");
            }
        }
    }

    /** Stable diagnostic identity for the mounted capability. */
    String id();

    /** Cheap path-only test; the decorator still validates the backing entry first. */
    boolean supports(SFMPath path);

    CompletableFuture<Page> resolveChildren(
            SFMExplorerResolver.ChildRequest request,
            SFMExplorerEntry backingEntry
    );
}
