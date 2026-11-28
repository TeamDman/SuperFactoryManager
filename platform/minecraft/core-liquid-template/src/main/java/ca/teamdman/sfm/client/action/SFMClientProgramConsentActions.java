{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_core and features.dev_119 %}
package ca.teamdman.sfm.client.action;

import ca.teamdman.sfm.client.registry.SFMClientActions;
import ca.teamdman.sfm.common.registry.SFMDeferredRegister;
import net.minecraftforge.eventbus.api.IEventBus;

public final class SFMClientProgramConsentActions {
    private static final SFMDeferredRegister<SFMClientAction<?>> REGISTERER = SFMClientActions.createContributor("sfm");
    static {
{% if features.dev_119 %}
        REGISTERER.register("client_program/consent/status", () -> new SFMClientProgramConsentAction(false));
        REGISTERER.register("client_program/consent/request", () -> new SFMClientProgramConsentAction(true));
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
{% if features.dev_119 %}
{% if features.dev_119 %}
        REGISTERER.register("client_program/consents/control", SFMClientProgramConsentControlAction::new);
{% endif %}
{% endif %}
{% endif %}
{% endif %}
    }
    private SFMClientProgramConsentActions() {}
    public static void register(IEventBus bus) { REGISTERER.register(bus); }
}
