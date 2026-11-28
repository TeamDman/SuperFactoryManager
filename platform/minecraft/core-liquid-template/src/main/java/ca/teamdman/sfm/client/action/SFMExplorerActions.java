{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.dev_core or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.dev_119 or features.dev_explorer_editor or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.action;

import ca.teamdman.sfm.SFM;
import ca.teamdman.sfm.client.registry.SFMClientActions;
import ca.teamdman.sfm.common.registry.SFMDeferredRegister;
import ca.teamdman.sfm.common.registry.SFMRegistryObject;
{% if targets.mc_1_21_1 %}
import net.neoforged.bus.api.IEventBus;
{% else %}
import net.minecraftforge.eventbus.api.IEventBus;
{% endif %}

/** Registered semantic explorer controls shared by widgets and the palette. */
public final class SFMExplorerActions {
    private static final SFMDeferredRegister<SFMClientAction<?>> REGISTERER =
            SFMClientActions.createContributor(SFM.MOD_ID);

{% if features.dev_explorer_editor or features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> NODE_EXPAND = register(
            "explorer/node/expand", SFMExplorerAction.Operation.NODE_EXPAND);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> NODE_COLLAPSE = register(
            "explorer/node/collapse", SFMExplorerAction.Operation.NODE_COLLAPSE);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> NODE_TOGGLE = register(
            "explorer/node/toggle", SFMExplorerAction.Operation.NODE_TOGGLE);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> NODE_REFRESH = register(
            "explorer/node/refresh", SFMExplorerAction.Operation.NODE_REFRESH);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> ROOT_ADD = register(
            "explorer/root/add", SFMExplorerAction.Operation.ROOT_ADD);
{% endif %}
{% if features.dev_explorer_editor and features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerRefreshAction> REFRESH =
            REGISTERER.register("explorer/refresh", SFMExplorerRefreshAction::new);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerParentAction> PARENT =
            REGISTERER.register("explorer/root/parent/set", SFMExplorerParentAction::new);
{% endif %}
{% if features.dev_explorer_editor or features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> ROOT_REMOVE = register(
            "explorer/root/remove", SFMExplorerAction.Operation.ROOT_REMOVE);
{% endif %}
{% if features.dev_explorer_editor and features.dev_core and features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerLocationEditAction> LOCATION_EDIT =
            REGISTERER.register("explorer/location/edit", SFMExplorerLocationEditAction::new);
{% endif %}
{% if features.dev_explorer_editor %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerLocationSetAction> LOCATION_SET =
            REGISTERER.register("explorer/location/set", SFMExplorerLocationSetAction::new);
{% endif %}
{% if features.dev_explorer_editor and features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerLocationCopyAction> LOCATION_COPY =
            REGISTERER.register("explorer/location/copy", SFMExplorerLocationCopyAction::new);
{% endif %}
{% if features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerRowCopyDetailsAction> ROW_DETAILS_COPY =
            REGISTERER.register("explorer/row/details/copy", SFMExplorerRowCopyDetailsAction::new);
{% endif %}
{% if features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerRowCopySummaryAction> ROW_SUMMARY_COPY =
            REGISTERER.register("explorer/row/summary/copy", SFMExplorerRowCopySummaryAction::new);
{% endif %}
{% if features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMItemstackPreviewRuleAction> PREVIEW_RULE_ADD =
            REGISTERER.register("explorer/itemstack_preview_rule/add", SFMItemstackPreviewRuleAction::new);
{% endif %}
{% if features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMItemstackPreviewRulePromptAction> PREVIEW_RULE_PROMPT =
            REGISTERER.register("explorer/itemstack_preview_rule/prompt/copy", SFMItemstackPreviewRulePromptAction::new);
{% endif %}
{% if features.inspection_workspace or features.dev_119 %}
{% if features.dev_119 or features.dev_explorer_editor %}
    static {
{% if features.dev_119 %}
        for (var kind : SFMExplorerCollectionCopySummaryAction.Kind.values())
            REGISTERER.register(kind.path(), () -> new SFMExplorerCollectionCopySummaryAction(kind));
{% endif %}
{% if features.dev_119 %}
        for (var kind : SFMExplorerCompactAction.Kind.values())
            REGISTERER.register(kind.path, () -> new SFMExplorerCompactAction(kind));
{% endif %}
{% if features.inspection_workspace or features.dev_explorer_editor and features.dev_119 %}
        for (var kind : SFMExplorerSearchAction.Kind.values())
            REGISTERER.register(kind.path, () -> new SFMExplorerSearchAction(kind));
{% endif %}
{% if features.dev_119 %}
{% if features.dev_119 %}
        for (var kind : SFMItemstackPreviewInspectionAction.Kind.values())
            REGISTERER.register(kind.path, () -> new SFMItemstackPreviewInspectionAction(kind));
{% endif %}
{% endif %}
{% if features.dev_119 %}
        for (var kind : SFMItemstackPreviewRuleToolsAction.Kind.values())
            REGISTERER.register(kind.path, () -> new SFMItemstackPreviewRuleToolsAction(kind));
{% endif %}
    }
{% endif %}
{% endif %}
{% if features.dev_explorer_editor or features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> VIEW_SET = register(
            "explorer/view/set", SFMExplorerAction.Operation.VIEW_SET);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> SORT_SET = register(
            "explorer/sort/set", SFMExplorerAction.Operation.SORT_SET);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> GROUP_SET = register(
            "explorer/group/set", SFMExplorerAction.Operation.GROUP_SET);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> ROOT_HOIST_SET = register(
            "explorer/root/hoist/set", SFMExplorerAction.Operation.HOIST_SET);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> PATH_DISPLAY_SET = register(
            "explorer/path-display/set", SFMExplorerAction.Operation.PATH_DISPLAY_SET);
{% endif %}
{% if features.dev_explorer_editor %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> FILTER_SET = register(
            "explorer/filter/set", SFMExplorerAction.Operation.FILTER_SET);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> FILTER_MATCH = register(
            "explorer/filter/match", SFMExplorerAction.Operation.FILTER_MATCH);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> FILTER_CLEAR = register(
            "explorer/filter/clear", SFMExplorerAction.Operation.FILTER_CLEAR);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> FIND_SET = register(
            "explorer/find/set", SFMExplorerAction.Operation.FIND_SET);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> FIND_MATCH = register(
            "explorer/find/match", SFMExplorerAction.Operation.FIND_MATCH);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> FIND_NEXT = register(
            "explorer/find/next", SFMExplorerAction.Operation.FIND_NEXT);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> FIND_PREVIOUS = register(
            "explorer/find/previous", SFMExplorerAction.Operation.FIND_PREVIOUS);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> FIND_CLEAR = register(
            "explorer/find/clear", SFMExplorerAction.Operation.FIND_CLEAR);
{% endif %}
{% if features.dev_explorer_editor or features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMPathOpenAction> PATH_OPEN =
            REGISTERER.register("path/open", SFMPathOpenAction::new);
{% endif %}
{% if features.dev_119 %}
{% if features.dev_explorer_editor or features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMRevealInExplorerAction> REVEAL =
            REGISTERER.register("explorer/reveal", SFMRevealInExplorerAction::new);
{% endif %}
{% endif %}
{% if features.dev_119 %}
{% if features.dev_explorer_editor or features.dev_119 %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMRevealHereAction> REVEAL_HERE =
            REGISTERER.register("explorer/reveal/here", SFMRevealHereAction::new);

{% endif %}
{% endif %}
{% if features.inspection_workspace or features.dev_119 and features.dev_explorer_editor and features.dev_core %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerDiffAction> DIFF =
            REGISTERER.register("explorer/diff", SFMExplorerDiffAction::new);
{% endif %}
{% if features.inspection_workspace %}
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerDiffCloseAction> DIFF_CLOSE =
            REGISTERER.register("explorer/diff/close", SFMExplorerDiffCloseAction::new);
    public static final SFMRegistryObject<SFMClientAction<?>, SFMExplorerDiffReopenAction> DIFF_REOPEN =
            REGISTERER.register("explorer/diff/reopen", SFMExplorerDiffReopenAction::new);
{% endif %}

    private SFMExplorerActions() {
    }

{% if features.dev_explorer_editor or features.dev_119 %}
    private static SFMRegistryObject<SFMClientAction<?>, SFMExplorerAction> register(
            String id,
            SFMExplorerAction.Operation operation
    ) {
        return REGISTERER.register(id, () -> new SFMExplorerAction(operation));
    }

{% endif %}
    public static void register(IEventBus bus) {
        REGISTERER.register(bus);
    }
}
