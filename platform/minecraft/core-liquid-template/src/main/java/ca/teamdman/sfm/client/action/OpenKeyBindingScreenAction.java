{% project_file_if features.keyboard_profiles %}
package ca.teamdman.sfm.client.action;

import ca.teamdman.sfm.client.screen.SFMKeyBindingScreen;
import ca.teamdman.sfm.client.screen.SFMScreenChangeHelpers;
import com.mojang.brigadier.context.CommandContext;
import net.minecraft.network.chat.Component;

public final class OpenKeyBindingScreenAction implements SFMClientAction<SFMClientActionContext> {
    @Override
    public Component title() {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
        return Component.literal("Open SFM Key Binds");
{% else %}
        return Component.literal("Manage SFM shortcuts");
{% endcase %}
    }

    @Override
    public Component description() {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
        return Component.literal("Open SFM's key-bind editor for client actions");
{% else %}
        return Component.literal("Add, disable, edit, or remove dynamic shortcuts for client actions");
{% endcase %}
    }

    @Override
    public SFMClientActionRequirement<SFMClientActionContext> requirement() {
        return SFMClientActionAvailability::available;
    }

    @Override
    public int execute(SFMClientActionContext target, CommandContext<SFMClientActionSource> context) {
        SFMScreenChangeHelpers.setOrPushScreen(new SFMKeyBindingScreen());
        return 1;
    }
}
