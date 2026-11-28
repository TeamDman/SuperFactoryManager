{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_119 %}
package ca.teamdman.sfm.client.action;

import ca.teamdman.sfm.client.registry.SFMClientActions;
import ca.teamdman.sfm.common.registry.SFMDeferredRegister;
import net.minecraftforge.eventbus.api.IEventBus;

public final class SFMClientProgramReadActions {
    private static final SFMDeferredRegister<SFMClientAction<?>> REGISTERER = SFMClientActions.createContributor("sfm");
    static {
{% if features.dev_119 %}
        REGISTERER.register("world/block_state/get", () -> new SFMClientProgramReadAction(false));
{% endif %}
{% if features.dev_119 %}
        REGISTERER.register("client_inbox/read", () -> new SFMClientProgramReadAction(true));
{% endif %}
    }
    private SFMClientProgramReadActions() {}
    public static void register(IEventBus bus) { REGISTERER.register(bus); }
}
