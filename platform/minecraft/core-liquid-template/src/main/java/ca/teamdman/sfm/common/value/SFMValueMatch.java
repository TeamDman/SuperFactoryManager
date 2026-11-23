{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.packet_values %}
package ca.teamdman.sfm.common.value;

import java.util.Map;
import java.util.Objects;

/** A successful structural match retaining the complete value and bindings. */
public record SFMValueMatch(
        SFMValue value,
        Map<String, SFMValue> bindings
) {
    public SFMValueMatch {
        Objects.requireNonNull(value);
        bindings = Map.copyOf(Objects.requireNonNull(bindings));
    }
}
