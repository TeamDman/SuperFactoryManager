{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.client_program_consent and features.confirmation_review_callbacks %}
{% project_file_if features.workspace_panel_lookup and features.workspace_panels and features.workspace_widget_hosts %}
package ca.teamdman.sfm.client.screen.workspace;

import ca.teamdman.sfm.client.action.SFMClientActionSource;
import ca.teamdman.sfm.client.program.ClientProgramConsentsPanel;
import com.mojang.brigadier.builder.LiteralArgumentBuilder;
import net.minecraft.resources.ResourceLocation;

public final class SFMClientProgramConsentsScreenType implements SFMClientScreenType {
    @Override public LiteralArgumentBuilder<SFMClientActionSource> createCommandNode(ResourceLocation id, Opener opener) {
        return LiteralArgumentBuilder.<SFMClientActionSource>literal(id.toString())
{% if features.workspace_panel_reopening %}
                .executes(context -> opener.open(context, new Recipe(id)));
{% else %}
                .executes(context -> opener.open(context, new ClientProgramConsentsPanel()));
{% endif %}
    }
{% if features.workspace_panel_reopening %}
    public record Recipe(ResourceLocation sceneTypeId) implements SFMPanelReopenRecipe {
        @Override public SFMScreenPanel reopen() { return new ClientProgramConsentsPanel(); }
    }
{% endif %}
}
