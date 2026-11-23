{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.client_control_cli or features.client_overlay_scenes or features.explorer_compaction or features.explorer_navigation or features.explorer_search or features.file_explorer or features.java_symbols or features.registry_explorer or features.release_review or features.selection_history or features.workspace_counterfactuals or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.explorer;

import java.util.Objects;
import java.util.Optional;

/** Immutable selector-visible metadata for one entity. */
public record SFMSelectorRepositoryEntry<I>(
        I id,
        Optional<String> name,
        boolean focused
) {
    public SFMSelectorRepositoryEntry {
        Objects.requireNonNull(id, "id");
        Objects.requireNonNull(name, "name");
        name.ifPresent(value -> {
            SFMCanonicalText.requireValidUnicode(value, "selector.invalid-repository-name");
            if (value.isEmpty()) {
                throw new IllegalArgumentException("Selector-visible names must not be empty");
            }
        });
    }

    public static <I> SFMSelectorRepositoryEntry<I> unnamed(I id, boolean focused) {
        return new SFMSelectorRepositoryEntry<>(id, Optional.empty(), focused);
    }

    public static <I> SFMSelectorRepositoryEntry<I> named(I id, String name) {
        return new SFMSelectorRepositoryEntry<>(id, Optional.of(name), false);
    }
}
