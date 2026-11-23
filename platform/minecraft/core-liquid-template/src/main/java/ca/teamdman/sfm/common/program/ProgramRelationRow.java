{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.packet_computation %}
package ca.teamdman.sfm.common.program;

import java.util.Objects;

/** One occurrence-preserving relation row. */
public record ProgramRelationRow(
        ProgramOccurrenceId occurrenceId,
        Object value
) {
    public ProgramRelationRow {
        Objects.requireNonNull(occurrenceId);
        Objects.requireNonNull(value);
    }

    public ProgramRelationRow mapValue(Object replacement) {
        return new ProgramRelationRow(occurrenceId, replacement);
    }
}
