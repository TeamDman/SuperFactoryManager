{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.focus_target_actions or features.typed_command_palette %}
package ca.teamdman.sfm.client.action;

import java.util.List;

/** A live UI surface exposing stable, action-addressable keyboard focus targets. */
public interface SFMFocusTargetHost {
    List<String> focusTargetIds();

    boolean focusTarget(String targetId);
}
