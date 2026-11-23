{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.packet_computation %}
package ca.teamdman.sfml.ast;

import ca.teamdman.sfm.common.value.SFMValuePattern;

import java.util.Objects;

public record ProgramPatternDeclaration(String alias, SFMValuePattern pattern) implements ASTNode {
    public ProgramPatternDeclaration {
        Objects.requireNonNull(alias);
        Objects.requireNonNull(pattern);
    }
}
