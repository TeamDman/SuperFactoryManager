{% project_file_if features.dev_core or features.dev_1192_only or features.dev_119 or features.dev_explorer_editor %}
package ca.teamdman.sfm.client;

{% if features.dev_core %}
import ca.teamdman.sfm.client.action.SFMCommandPaletteActions;
{% endif %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMClientProgramConsentActions;
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMClientProgramReadActions;
{% endif %}
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
{% if features.dev_core %}
{% if features.dev_core %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core %}
import ca.teamdman.sfm.client.action.SFMDeveloperActions;
{% else %}
{% if features.dev_119 %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMDeveloperActions;
{% else %}
{% if features.dev_explorer_editor and features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMDeveloperActions;
{% endif %}
{% endif %}
{% endif %}
{% endif %}
{% else %}
import ca.teamdman.sfm.client.action.SFMDeveloperActions;
{% endcase %}
{% endif %}
{% endif %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMDocumentHistoryActions;
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_explorer_editor or features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMExplorerActions;
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMOverlayActions;
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMPacketActions;
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMReviewActions;
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMRouteComparisonActions;
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMSpatialActions;
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMSymbolActions;
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMTerminalDisplayActions;
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMTooltipModeActions;
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMTrajectoryActions;
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMWorkspaceCounterfactualActions;
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.action.SFMWorkspaceLifecycleActions;
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.command.SFMCommandHistoryService;
{% endif %}
{% endif %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.net.SFMMultiplayerClientRuntime;
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
{% if features.dev_core %}
import ca.teamdman.sfm.client.registry.SFMClientActions;
{% endif %}
{% if features.dev_core %}
import ca.teamdman.sfm.client.registry.SFMClientScreenTypes;
{% endif %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core %}
import ca.teamdman.sfm.client.registry.SFMKeyboardUsageSituationRegistrations;
{% endif %}
{% if features.dev_core %}
import ca.teamdman.sfm.client.registry.SFMKeyboardUsageSituations;
{% endif %}
import ca.teamdman.sfm.client.registry.SFMMenuScreens;
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4" %}
import ca.teamdman.sfm.client.registry.SFMMenuScreens;
{% when "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
import ca.teamdman.sfm.client.registry.SFMTextEditorActions;
import ca.teamdman.sfm.client.registry.SFMTextEditors;
{% if features.dev_core %}
{% if features.dev_core %}
import ca.teamdman.sfm.client.screen.text_editor.SFMDocumentActionTarget;
{% endif %}
{% endif %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.screen.workspace.SFMRouteComparisonScreenType;
{% endif %}
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
{% if features.dev_core %}
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspaceScreenTypes;
{% endif %}
{% case minecraft_version %}
{% when "1.19.2" %}
import net.minecraftforge.fml.event.lifecycle.FMLClientSetupEvent;
import net.minecraftforge.fml.javafmlmod.FMLJavaModLoadingContext;
{% when "1.19.4", "1.20", "1.20.1" %}
import ca.teamdman.sfm.common.util.MCVersionDependentBehaviour;
import net.minecraftforge.eventbus.api.IEventBus;
import net.minecraftforge.fml.event.lifecycle.FMLClientSetupEvent;
{% when "1.20.2", "1.20.3", "1.20.4" %}
import ca.teamdman.sfm.common.util.MCVersionDependentBehaviour;
import net.neoforged.bus.api.IEventBus;
import net.neoforged.fml.event.lifecycle.FMLClientSetupEvent;
{% when "1.21", "1.21.1", "26.1.2" %}
import ca.teamdman.sfm.common.util.MCVersionDependentBehaviour;
import net.neoforged.bus.api.IEventBus;
{% endcase %}

{% case minecraft_version %}
{% when "1.19.2" %}
/**
 * Owns registrations whose classes may reference Minecraft client-only types.
 *
 * <p>The common mod constructor calls this class only through Forge's dist executor, so dedicated
 * servers can discover and run GameTests without resolving GUI classes.</p>
 */
{% when "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
/** Kept behind the common entrypoint's physical-client guard to avoid resolving GUI types on a server. */
{% endcase %}
public final class SFMClientRegistrations {
    private SFMClientRegistrations() {
    }

{% case minecraft_version %}
{% when "1.19.2" %}
    public static void register() {
        var bus = FMLJavaModLoadingContext.get().getModEventBus();
{% when "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
    @MCVersionDependentBehaviour
    public static void register(IEventBus bus) {
{% endcase %}
        SFMTextEditors.register(bus);
        SFMTextEditorActions.register(bus);
{% if features.dev_core %}
        SFMClientActions.register(bus);
{% endif %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core %}
        SFMKeyboardUsageSituations.register(bus);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
{% if features.dev_core %}
        SFMClientScreenTypes.register(bus);
{% endif %}
{% if features.dev_core %}
        SFMWorkspaceScreenTypes.register(bus);
{% endif %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core %}
{% if features.dev_119 %}
        SFMRouteComparisonScreenType.register(bus);
{% endif %}
{% endif %}

{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
{% if features.dev_core %}
{% if features.dev_core %}
        SFMDocumentActionTarget.Actions.register(bus);
{% endif %}
{% endif %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core %}
{% if features.dev_119 %}
        SFMDocumentHistoryActions.register(bus);
{% endif %}
{% endif %}

{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
{% if features.dev_core %}
        SFMCommandPaletteActions.register(bus);
{% if features.inspection_workspace and targets.mc_1_21_1 %}
        ca.teamdman.sfm.client.action.SFMExplorerActions.register(bus);
{% endif %}
{% endif %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core %}
{% if features.dev_explorer_editor or features.dev_119 %}
        SFMExplorerActions.register(bus);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
        SFMOverlayActions.register(bus);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
        SFMTooltipModeActions.register(bus);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
{% if features.dev_119 %}
        SFMPacketActions.register(bus);
{% endif %}
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
        SFMClientProgramConsentActions.register(bus);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
        SFMClientProgramReadActions.register(bus);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
        SFMTerminalDisplayActions.register(bus);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
        SFMSymbolActions.register(bus);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
        SFMSpatialActions.register(bus);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
        SFMTrajectoryActions.register(bus);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
        SFMReviewActions.register(bus);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
        SFMRouteComparisonActions.register(bus);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
        SFMWorkspaceCounterfactualActions.register(bus);
{% endif %}
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}
        SFMWorkspaceLifecycleActions.register(bus);
{% endif %}
{% endif %}

{% if features.dev_core %}
        SFMKeyboardUsageSituationRegistrations.register(bus);
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
{% if features.dev_core %}
{% if features.dev_core %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_core %}
        SFMDeveloperActions.register(bus);
{% else %}
{% if features.dev_119 %}
{% if features.dev_119 %}
        SFMDeveloperActions.register(bus);
{% else %}
{% if features.dev_explorer_editor and features.dev_119 %}
        SFMDeveloperActions.register(bus);
{% endif %}
{% endif %}
{% endif %}
{% endif %}
{% else %}
        SFMDeveloperActions.register(bus);
{% endcase %}
{% endif %}
{% endif %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
        bus.addListener((FMLClientSetupEvent event) -> {
{% if features.dev_119 %}
            SFMMultiplayerClientRuntime.initialize();
{% endif %}
            SFMMenuScreens.register();
{% if features.dev_core %}
{% if features.dev_119 %}
            SFMCommandHistoryService.initializeDefault();
{% endif %}
{% endif %}
{% if features.dev_core %}
            SFMClientActions.commandTree();
{% endif %}
        });
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4" %}
        bus.addListener((FMLClientSetupEvent event) -> {
            SFMMenuScreens.register();
{% if features.dev_core %}
            SFMClientActions.commandTree();
{% endif %}
        });
{% when "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
    }
}
