{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_program_actions %}
package ca.teamdman.sfm.client.action;

import ca.teamdman.sfm.common.value.SFMValue;

@FunctionalInterface
public interface SFMClientActionProgrammaticHandler {
    /** Input has passed the descriptor, live-context, consent, scope and budget checks. */
    SFMValue invoke(SFMValue validatedInput, SFMClientActionProgrammaticContext context);
}
