{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_core and features.dev_119 %}
{% project_file_if features.dev_119 and features.dev_core %}
package ca.teamdman.sfm.client.screen.workspace;

import ca.teamdman.sfm.client.action.SFMClientActionSource;
import ca.teamdman.sfm.client.program.ClientProgramConsentsPanel;
import com.mojang.brigadier.builder.LiteralArgumentBuilder;
import net.minecraft.resources.ResourceLocation;

public final class SFMClientProgramConsentsScreenType implements SFMClientScreenType {
    @Override public LiteralArgumentBuilder<SFMClientActionSource> createCommandNode(ResourceLocation id, Opener opener) {
        return LiteralArgumentBuilder.<SFMClientActionSource>literal(id.toString())
{% if features.dev_119 %}
                .executes(context -> opener.open(context, new Recipe(id)));
{% else %}
                .executes(context -> opener.open(context, new ClientProgramConsentsPanel()));
{% endif %}
    }
{% if features.dev_119 %}
    public record Recipe(ResourceLocation sceneTypeId) implements SFMPanelReopenRecipe {
        @Override public SFMScreenPanel reopen() { return new ClientProgramConsentsPanel(); }
    }
{% endif %}
}
