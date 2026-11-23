{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.client_control_cli or features.explorer_compaction or features.explorer_navigation or features.explorer_search or features.file_explorer or features.java_symbols or features.registry_explorer or features.release_review or features.workspace_counterfactuals or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.explorer.action;

import ca.teamdman.sfm.client.explorer.SFMPath;

import java.util.Objects;
import java.util.Optional;
import java.util.Set;
import java.util.TreeSet;

/** Pure compatibility check used while preflighting explorer transactions. */
@FunctionalInterface
public interface SFMExplorerPathPolicy {
    Optional<String> incompatibility(SFMPath path);

    default boolean supports(SFMPath path) {
        return incompatibility(path).isEmpty();
    }

    static SFMExplorerPathPolicy schemes(Set<String> schemes) {
        Objects.requireNonNull(schemes, "schemes");
        Set<String> supported = Set.copyOf(new TreeSet<>(schemes));
        if (supported.isEmpty()) throw new IllegalArgumentException("At least one path scheme is required");
        return path -> supported.contains(Objects.requireNonNull(path, "path").scheme())
                ? Optional.empty()
                : Optional.of("Explorer does not support path scheme `" + path.scheme() + "`");
    }
}
