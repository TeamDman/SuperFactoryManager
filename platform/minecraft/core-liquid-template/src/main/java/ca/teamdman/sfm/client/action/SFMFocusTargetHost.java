{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_119 %}
package ca.teamdman.sfm.client.action;

import java.util.List;

/** A live UI surface exposing stable, action-addressable keyboard focus targets. */
public interface SFMFocusTargetHost {
    List<String> focusTargetIds();

    boolean focusTarget(String targetId);
}
