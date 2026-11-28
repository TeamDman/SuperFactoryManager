{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_core %}
{% project_file_if features.dev_119 %}
package ca.teamdman.sfm.client.action;

import ca.teamdman.sfm.SFM;
import ca.teamdman.sfm.client.registry.SFMClientActions;
{% if features.dev_119 and features.dev_explorer_editor and features.dev_core %}
import ca.teamdman.sfm.client.symbol.SFMSymbolInspectionFormatters;
{% endif %}
import ca.teamdman.sfm.common.registry.SFMDeferredRegister;
import ca.teamdman.sfm.common.registry.SFMRegistryObject;
import net.minecraftforge.eventbus.api.IEventBus;

/** Registered semantic symbol-navigation controls. */
public final class SFMSymbolActions {
    private static final SFMDeferredRegister<SFMClientAction<?>> REGISTERER =
            SFMClientActions.createContributor(SFM.MOD_ID);

{% if features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMJumpToDefinitionAction> OPEN_DEFINITION =
            REGISTERER.register("symbol/definition/open", SFMJumpToDefinitionAction::new);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMFindReferencesAction> OPEN_REFERENCES =
            REGISTERER.register("symbol/references/open", SFMFindReferencesAction::new);
{% endif %}
{% if features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMContextActionsOpenAction> OPEN_CONTEXT_ACTIONS =
            REGISTERER.register("context/actions/open", SFMContextActionsOpenAction::new);
{% endif %}
{% if features.dev_119 and features.dev_explorer_editor and features.dev_core %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMSymbolCopyAction> COPY_DETAILS =
            copy(SFMSymbolInspectionFormatters.Projection.DETAILS);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMSymbolCopyAction> COPY_FILE =
            copy(SFMSymbolInspectionFormatters.Projection.FILE);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMSymbolCopyAction> COPY_LINE =
            copy(SFMSymbolInspectionFormatters.Projection.LINE);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMSymbolCopyAction> COPY_COLUMN =
            copy(SFMSymbolInspectionFormatters.Projection.COLUMN);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMSymbolCopyAction> COPY_BOUNDS =
            copy(SFMSymbolInspectionFormatters.Projection.BOUNDS);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMSymbolCopyAction> COPY_LOGICAL_PATH =
            copy(SFMSymbolInspectionFormatters.Projection.LOGICAL_PATH);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMSymbolCopyAction> COPY_ACCESS_TRANSFORMER_REFERENCE =
            copy(SFMSymbolInspectionFormatters.Projection.ACCESS_TRANSFORMER_REFERENCE);

{% endif %}
    private SFMSymbolActions() {
    }

{% if features.dev_119 and features.dev_explorer_editor and features.dev_core %}
    private static SFMRegistryObject<SFMClientAction<?>, SFMSymbolCopyAction> copy(
            SFMSymbolInspectionFormatters.Projection projection
    ) {
        return REGISTERER.register("symbol/copy/" + projection.path(), () -> new SFMSymbolCopyAction(projection));
    }

{% endif %}
    public static void register(IEventBus bus) {
        REGISTERER.register(bus);
    }
}
