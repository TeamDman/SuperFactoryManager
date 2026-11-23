{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.packet_computation %}
package ca.teamdman.sfml.ast;

import java.util.Objects;

public record ProgramPlayerDeclaration(String alias, String playerName) implements ASTNode {
    public ProgramPlayerDeclaration {
        Objects.requireNonNull(alias);
        Objects.requireNonNull(playerName);
    }
}
