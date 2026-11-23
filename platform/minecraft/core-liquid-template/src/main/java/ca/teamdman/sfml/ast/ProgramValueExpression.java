{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.packet_computation %}
package ca.teamdman.sfml.ast;

import ca.teamdman.sfm.common.program.ProgramContext;
import ca.teamdman.sfm.common.program.ProgramRelation;

public interface ProgramValueExpression extends ASTNode {
    ProgramRelation evaluate(ProgramContext context);
}
