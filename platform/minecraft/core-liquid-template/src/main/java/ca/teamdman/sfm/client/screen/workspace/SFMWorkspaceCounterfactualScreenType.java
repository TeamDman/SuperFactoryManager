{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.client_properties and features.editor_document_panels %}
{% project_file_if features.workspace_counterfactuals and features.workspace_panel_reopening %}
package ca.teamdman.sfm.client.screen.workspace;

import ca.teamdman.sfm.client.action.SFMClientActionSource;
import ca.teamdman.sfm.client.history.workspace.SFMWorkspaceCounterfactualRuntime;
import ca.teamdman.sfm.client.screen.history.workspace.SFMWorkspaceCounterfactualExplorerPanel;
import com.mojang.brigadier.builder.LiteralArgumentBuilder;
import net.minecraft.resources.ResourceLocation;

import java.util.Objects;

/** Fresh ordinary Explorer/Text Editor V3 scene for the bounded X5 journey. */
public final class SFMWorkspaceCounterfactualScreenType implements SFMClientScreenType {
    @Override
    public LiteralArgumentBuilder<SFMClientActionSource> createCommandNode(
            ResourceLocation screenTypeId,
            Opener opener
    ) {
        return LiteralArgumentBuilder.<SFMClientActionSource>literal(screenTypeId.toString())
                .executes(context -> opener.open(context, new Recipe(screenTypeId)));
    }

    public record Recipe(ResourceLocation sceneTypeId) implements SFMPanelReopenRecipe {
        public Recipe {
            Objects.requireNonNull(sceneTypeId, "sceneTypeId");
        }

        @Override
        public SFMWorkspaceCounterfactualExplorerPanel reopen() {
            return SFMWorkspaceCounterfactualRuntime.get().openScene();
        }
    }
}
