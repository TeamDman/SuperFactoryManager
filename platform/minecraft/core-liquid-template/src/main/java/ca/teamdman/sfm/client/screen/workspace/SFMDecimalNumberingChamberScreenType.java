{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.canvas_text_editor and features.client_actions and features.client_properties %}
{% project_file_if features.editor_document_panels and features.trajectory_panels and features.workspace_panel_reopening %}
package ca.teamdman.sfm.client.screen.workspace;

import ca.teamdman.sfm.client.action.SFMClientActionSource;
import ca.teamdman.sfm.client.screen.history.chamber.SFMDecimalNumberingChamberPanel;
import com.mojang.brigadier.builder.LiteralArgumentBuilder;
import net.minecraft.resources.ResourceLocation;

import java.util.Objects;

/** Registered fresh-session scene for the supervised temporal-numbering chamber. */
public final class SFMDecimalNumberingChamberScreenType implements SFMClientScreenType {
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
        public SFMDecimalNumberingChamberPanel reopen() {
            return SFMDecimalNumberingChamberPanel.createForCurrentCheckout();
        }
    }
}
