{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.packet_computation %}
package ca.teamdman.sfml.ast;

import ca.teamdman.sfm.common.value.SFMValuePattern;

import java.util.Objects;

public record PatternFieldDefinition(
        String name,
        SFMValuePattern pattern
) implements ASTNode {
    public PatternFieldDefinition {
        Objects.requireNonNull(name);
        Objects.requireNonNull(pattern);
    }
}
