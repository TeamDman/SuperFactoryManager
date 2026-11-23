{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.keyboard_profiles or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.keybinding;

import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceLocation;

import java.util.List;
import java.util.Objects;

/** Contributor-defined keyboard scope with stable ancestry metadata. */
public record SFMKeyboardUsageSituation(
        Component title,
        Component description,
        List<ResourceLocation> parents
) {
    public SFMKeyboardUsageSituation {
        Objects.requireNonNull(title);
        Objects.requireNonNull(description);
        parents = List.copyOf(parents);
    }
}
