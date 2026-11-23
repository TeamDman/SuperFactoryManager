{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_frame_render and features.client_inbox and features.client_program_actions %}
{% project_file_if features.client_program_reads and features.terminal_frame_metadata and features.terminal_keyboard_input %}
{% project_file_if features.touch_display_terminal_mount and features.workspace_panel_reopening and features.workspace_panels %}
{% project_file_if features.workspace_widget_hosts %}
{% project_file_if features.terminal_properties or features.terminal_remote or features.terminal_vox_runtime %}
package ca.teamdman.sfm.client.screen.workspace;

import ca.teamdman.sfm.client.action.SFMClientActionSource;
import ca.teamdman.sfm.client.terminal.TouchDisplayTerminalMountsPanel;
import com.mojang.brigadier.builder.LiteralArgumentBuilder;
import net.minecraft.resources.ResourceLocation;

public final class SFMTerminalMountsScreenType implements SFMClientScreenType {
    @Override public LiteralArgumentBuilder<SFMClientActionSource> createCommandNode(ResourceLocation id, Opener opener) {
        return LiteralArgumentBuilder.<SFMClientActionSource>literal(id.toString()).executes(context -> opener.open(context, new Recipe(id)));
    }
    public record Recipe(ResourceLocation sceneTypeId) implements SFMPanelReopenRecipe {
        @Override public SFMScreenPanel reopen() { return new TouchDisplayTerminalMountsPanel(); }
    }
}
