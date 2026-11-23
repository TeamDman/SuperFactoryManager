{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.workspace_panel_reopening or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.workspace;

import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceLocation;

import java.util.Optional;

/** Immutable typed reconstruction data for creating another independent panel. */
public interface SFMPanelReopenRecipe {
    ResourceLocation sceneTypeId();

    default Optional<Component> unavailableReason(SFMPanelReopenContext context) {
        return Optional.empty();
    }

    SFMScreenPanel reopen();
}
