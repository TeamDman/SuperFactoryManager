{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.dev_explorer_editor or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.context;

import java.util.Objects;

/** Immutable primary or supplemental editor cursor. */
public record SFMContextCursorProjection(
        String id,
        SFMContextPosition position,
        boolean primary,
        boolean active
) {
    public SFMContextCursorProjection {
        Objects.requireNonNull(id, "id");
        if (id.isBlank()) throw new IllegalArgumentException("Cursor id must not be blank");
        Objects.requireNonNull(position, "position");
    }
}
