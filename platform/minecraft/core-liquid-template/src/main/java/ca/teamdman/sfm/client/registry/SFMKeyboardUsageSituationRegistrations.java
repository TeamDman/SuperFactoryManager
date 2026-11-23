{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.keyboard_profiles or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.registry;

import ca.teamdman.sfm.SFM;
import ca.teamdman.sfm.client.keybinding.SFMKeyboardUsageSituation;
import ca.teamdman.sfm.common.registry.SFMDeferredRegister;
import net.minecraft.network.chat.Component;
{% if targets.mc_1_21_1 %}
import net.neoforged.bus.api.IEventBus;
{% else %}
import net.minecraftforge.eventbus.api.IEventBus;
{% endif %}

import java.util.List;

/** SFM's own contributions to the extensible situation registry. */
public final class SFMKeyboardUsageSituationRegistrations {
    private static final SFMDeferredRegister<SFMKeyboardUsageSituation> REGISTERER =
            SFMKeyboardUsageSituations.createContributor(SFM.MOD_ID);

    static {
        for (var id : List.of(SFMKeyboardUsageSituations.EXPLORER, SFMKeyboardUsageSituations.EXPLORER_SEARCH,
                SFMKeyboardUsageSituations.EXPLORER_FIND, SFMKeyboardUsageSituations.EXPLORER_FILTER))
            REGISTERER.register(id.getPath(), () -> SFMKeyboardUsageSituations.builtIns().get(id));
        REGISTERER.register("global", () -> new SFMKeyboardUsageSituation(
                Component.literal("Global"),
                Component.literal("Active across Minecraft and other mods"),
                List.of()));
        REGISTERER.register("workspace", () -> new SFMKeyboardUsageSituation(
                Component.literal("SFM workspace"),
                Component.literal("Active while an SFM panel workspace is open"),
                List.of(SFMKeyboardUsageSituations.GLOBAL)));
        REGISTERER.register("default", () -> new SFMKeyboardUsageSituation(
                Component.literal("SFM default control"),
                Component.literal("Active for ordinary controls in an SFM workspace"),
                List.of(SFMKeyboardUsageSituations.WORKSPACE)));
        REGISTERER.register("text_editor", () -> new SFMKeyboardUsageSituation(
                Component.literal("SFM text editor"),
                Component.literal("Active while an SFM text editor owns keyboard input"),
                List.of(SFMKeyboardUsageSituations.DEFAULT)));
        REGISTERER.register("command_palette", () -> new SFMKeyboardUsageSituation(
                Component.literal("SFM command palette"),
                Component.literal("Active while the SFM command palette owns keyboard input"),
                List.of(SFMKeyboardUsageSituations.TEMPORAL_DOCUMENT)));
        REGISTERER.register("terminal", () -> new SFMKeyboardUsageSituation(
                Component.literal("SFM terminal"),
                Component.literal("Active while the Rust terminal viewport owns keyboard input"),
                List.of(SFMKeyboardUsageSituations.DEFAULT)));
    }

    private SFMKeyboardUsageSituationRegistrations() {
    }

    public static void register(IEventBus bus) {
        REGISTERER.register(bus);
    }
}
