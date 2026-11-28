{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_core and features.dev_119 %}
package ca.teamdman.sfm.client.action;

import ca.teamdman.sfm.client.registry.SFMClientActions;
import ca.teamdman.sfm.common.registry.SFMDeferredRegister;
import net.minecraftforge.eventbus.api.IEventBus;

public final class SFMTerminalDisplayActions {
    private static final SFMDeferredRegister<SFMClientAction<?>> REGISTERER = SFMClientActions.createContributor("sfm");
    static {
{% if features.dev_119 %}
{% if features.dev_core or features.dev_119 %}
        REGISTERER.register("terminal/display", () -> new SFMTerminalDisplayAction(SFMTerminalDisplayAction.Kind.DISPLAY));
        REGISTERER.register("terminal/input/status", () -> new SFMTerminalDisplayAction(SFMTerminalDisplayAction.Kind.INPUT_STATUS));
        REGISTERER.register("terminal/input", () -> new SFMTerminalDisplayAction(SFMTerminalDisplayAction.Kind.INPUT_EFFECT));
{% endif %}
{% endif %}
{% if features.dev_119 %}
{% if features.dev_core or features.dev_119 %}
{% if features.dev_core and features.dev_119 %}
        REGISTERER.register("terminal/mounts/control", SFMTerminalMountsControlAction::new);
{% endif %}
{% endif %}
{% endif %}
    }
    private SFMTerminalDisplayActions() {}
    public static void register(IEventBus bus) { REGISTERER.register(bus); }
}
