{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.manager_editor_actions or features.workspace_panels or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.action;

import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceLocation;

import java.util.Optional;

/**
 * Stable semantic metadata for a visible SFM control.
 *
 * <p>This deliberately describes the control independently of its rendering
 * implementation.  Vanilla widgets, panel widgets, and future addressable
 * explorer entries can all expose the same contract to audits and action
 * discovery.</p>
 */
public interface SFMActionElement {
    ResourceLocation elementId();

    ResourceLocation keyboardUsageSituationId();

    Component narration();

    Optional<String> actionDraft();

    /** Whether the element participates in keyboard focus traversal. */
    boolean isKeyboardReachable();
}
