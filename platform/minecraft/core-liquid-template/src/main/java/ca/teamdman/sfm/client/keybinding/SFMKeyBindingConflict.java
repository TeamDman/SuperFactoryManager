{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.keyboard_profiles or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.keybinding;

import net.minecraft.resources.ResourceLocation;

import java.util.List;

/** Equal-specificity complete matches which are intentionally not double-fired. */
public record SFMKeyBindingConflict(
        ResourceLocation situationId,
        SFMKeySequence sequence,
        List<String> bindingIds
) {
    public SFMKeyBindingConflict {
        bindingIds = bindingIds.stream().sorted().toList();
    }
}
