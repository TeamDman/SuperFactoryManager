{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_core and features.dev_119 %}
{% project_file_if features.dev_119 %}
{% project_file_if features.dev_119 or features.dev_core %}
package ca.teamdman.sfm.client.screen.workspace;

import ca.teamdman.sfm.client.action.SFMClientActionSource;
import ca.teamdman.sfm.client.terminal.SFMTerminalPanel;
import ca.teamdman.sfm.client.terminal.SFMTerminalServiceFactory;
import com.mojang.brigadier.builder.LiteralArgumentBuilder;
import net.minecraft.resources.ResourceLocation;

import java.net.InetSocketAddress;
import java.util.Objects;

/** The Rust-authoritative terminal scene used by {@code sfm:panel/open}. */
public final class SFMTerminalScreenType implements SFMClientScreenType {
    @Override
    public LiteralArgumentBuilder<SFMClientActionSource> createCommandNode(
            ResourceLocation screenTypeId,
            Opener opener
    ) {
        return LiteralArgumentBuilder.<SFMClientActionSource>literal(screenTypeId.toString())
                .executes(context -> opener.open(context, new Recipe(
                        screenTypeId,
                        SFMTerminalServiceFactory.configuredEndpoint().orElseThrow()
                )));
    }

    public record Recipe(
            ResourceLocation sceneTypeId,
            InetSocketAddress endpoint
    ) implements SFMPanelReopenRecipe {
        public Recipe {
            Objects.requireNonNull(sceneTypeId);
            Objects.requireNonNull(endpoint);
        }

        @Override
        public SFMTerminalPanel reopen() {
            return new SFMTerminalPanel(SFMTerminalServiceFactory.createRustOrUnavailable(endpoint));
        }
    }
}
