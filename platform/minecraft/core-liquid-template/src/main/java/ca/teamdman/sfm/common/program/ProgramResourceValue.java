{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.packet_computation %}
package ca.teamdman.sfm.common.program;

import ca.teamdman.sfm.common.resourcetype.ResourceType;

import java.util.Objects;

/** A copied, single-unit resource value captured by an input binding. */
public record ProgramResourceValue(
        ResourceType<?, ?, ?> resourceType,
        Object stack
) {
    public ProgramResourceValue {
        Objects.requireNonNull(resourceType);
        Objects.requireNonNull(stack);
    }

    @SuppressWarnings({"rawtypes", "unchecked"})
    public static ProgramResourceValue fromObservation(ProgramResourceObservation observation) {
        ResourceType type = observation.resourceType();
        return new ProgramResourceValue(type, type.withCount(observation.stack(), 1));
    }
}
