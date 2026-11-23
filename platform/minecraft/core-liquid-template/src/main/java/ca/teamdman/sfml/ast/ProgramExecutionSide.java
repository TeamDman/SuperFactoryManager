{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.sfml_execution_side %}
package ca.teamdman.sfml.ast;

/** Logical execution host, independent of the physical client/dedicated-server distribution. */
public enum ProgramExecutionSide {
    CLIENT,
    SERVER
}
