{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.spatial_coverage %}
package ca.teamdman.sfm.client.action;

import ca.teamdman.sfm.SFM;
import ca.teamdman.sfm.client.registry.SFMClientActions;
import ca.teamdman.sfm.common.registry.SFMDeferredRegister;
import ca.teamdman.sfm.common.registry.SFMRegistryObject;
import net.minecraftforge.eventbus.api.IEventBus;

/** Registered spatial-analysis actions. */
public final class SFMSpatialActions {
    private static final SFMDeferredRegister<SFMClientAction<?>> REGISTERER =
            SFMClientActions.createContributor(SFM.MOD_ID);

{% if features.workspace_panel_actions or features.client_screen_actions or features.workspace_lifecycle %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMSpatialCoverageRunAction> RUN_COVERAGE =
            REGISTERER.register("spatial/coverage/run", SFMSpatialCoverageRunAction::new);

{% endif %}
    private SFMSpatialActions() {
    }

    public static void register(IEventBus bus) {
        REGISTERER.register(bus);
    }
}
