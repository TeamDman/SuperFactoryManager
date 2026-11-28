{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_119 %}
package ca.teamdman.sfm.common.program;

/** A trigger-local resource that must be released when its execution ends. */
@FunctionalInterface
public interface ProgramEphemeralResource {
    void free();
}
