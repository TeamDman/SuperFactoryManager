{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.trajectory_panels %}
package ca.teamdman.sfm.client.action;

import ca.teamdman.sfm.SFM;
import ca.teamdman.sfm.client.registry.SFMClientActions;
import ca.teamdman.sfm.common.registry.SFMDeferredRegister;
import ca.teamdman.sfm.common.registry.SFMRegistryObject;
import net.minecraftforge.eventbus.api.IEventBus;

/** Registered trajectory-machine controls shared by History Graph widgets and the palette. */
public final class SFMTrajectoryActions {
    private static final SFMDeferredRegister<SFMClientAction<?>> REGISTERER =
            SFMClientActions.createContributor(SFM.MOD_ID);

    public static final SFMRegistryObject<SFMClientAction<?>, SFMTrajectoryMachineAction> PLAN = register(
            SFMTrajectoryMachineAction.Kind.PLAN);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMTrajectoryMachineAction> STEP = register(
            SFMTrajectoryMachineAction.Kind.STEP);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMTrajectoryMachineAction> RUN = register(
            SFMTrajectoryMachineAction.Kind.RUN);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMTrajectoryMachineAction> PAUSE = register(
            SFMTrajectoryMachineAction.Kind.PAUSE);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMTrajectoryMachineAction> REPLAN = register(
            SFMTrajectoryMachineAction.Kind.REPLAN);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMTrajectoryMachineAction> SELECT_ROUTE = register(
            SFMTrajectoryMachineAction.Kind.SELECT_ROUTE);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMTrajectoryMachineAction> INSPECT_COST = register(
            SFMTrajectoryMachineAction.Kind.INSPECT_COST);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMTrajectoryMachineAction>
            SELECT_ALL_HYPHEN_MARKERS = register(SFMTrajectoryMachineAction.Kind.SELECT_ALL_HYPHEN_MARKERS);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMTrajectoryMachineAction>
            REPLACE_DECIMAL_SEQUENCE = register(SFMTrajectoryMachineAction.Kind.REPLACE_DECIMAL_SEQUENCE);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMTrajectoryMachineAction> EXACT_REPLAY = register(
            SFMTrajectoryMachineAction.Kind.EXACT_REPLAY);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMTrajectoryMachineAction> SEMANTIC_REBASE = register(
            SFMTrajectoryMachineAction.Kind.SEMANTIC_REBASE);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMTrajectoryMachineAction>
            INSPECT_CAUSAL_ARCHIVE = register(SFMTrajectoryMachineAction.Kind.INSPECT_CAUSAL_ARCHIVE);

    private SFMTrajectoryActions() {
    }

    private static SFMRegistryObject<SFMClientAction<?>, SFMTrajectoryMachineAction> register(
            SFMTrajectoryMachineAction.Kind kind
    ) {
        return REGISTERER.register(kind.path(), () -> new SFMTrajectoryMachineAction(kind));
    }

    public static void register(IEventBus bus) {
        REGISTERER.register(bus);
    }
}
