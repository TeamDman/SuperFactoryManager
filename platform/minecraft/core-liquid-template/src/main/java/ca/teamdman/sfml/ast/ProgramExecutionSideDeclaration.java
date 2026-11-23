{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.sfml_execution_side %}
package ca.teamdman.sfml.ast;

import java.util.Objects;

/** Optional source assertion; it never chooses or changes the actual execution host. */
public record ProgramExecutionSideDeclaration(ProgramExecutionSide side) implements ASTNode {
    public ProgramExecutionSideDeclaration {
        Objects.requireNonNull(side, "side");
    }

    @Override
    public String toString() {
        return side + " BTW";
    }
}
