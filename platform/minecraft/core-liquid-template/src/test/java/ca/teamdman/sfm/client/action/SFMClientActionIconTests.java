{% project_file_if features.dev_core %}
{% project_file_if features.dev_119 or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
package ca.teamdman.sfm.client.action;

{% if features.dev_119 %}
{% else %}
import ca.teamdman.sfm.client.screen.SFMTitleScreenDevScreen;
{% endif %}
import org.junit.jupiter.api.Test;

{% if features.dev_119 %}
{% else %}
{% if features.dev_legacy_review %}
import static org.junit.jupiter.api.Assertions.assertEquals;
{% endif %}
{% endif %}
import static org.junit.jupiter.api.Assertions.assertTrue;

public class SFMClientActionIconTests {
    private static final SFMClientActionContext CONTEXT = SFMClientActionContext.create(null, () -> true);
{% if features.dev_119 %}
{% else %}
{% if features.dev_legacy_review %}

    @Test
    public void fileExplorerActionReusesDirectoryPresentationIcon() {
        OpenTitleScreenDevScreenAction action = new OpenTitleScreenDevScreenAction(
                SFMTitleScreenDevScreen.FILE_EXPLORER
        );

        var icon = action.itemIcon(CONTEXT);

        assertTrue(icon.isPresent());
        assertEquals("minecraft:chest", icon.orElseThrow().requestedItem().toString());
        assertEquals("directory", icon.orElseThrow().accessibleLabel());
    }
{% endif %}
{% endif %}

    @Test
    public void unrelatedDeveloperActionRetainsTextOnlyFallback() {
{% if features.dev_119 %}
        OpenDeveloperPanelAction action = new OpenDeveloperPanelAction(
                OpenDeveloperPanelAction.Scene.TEXT_EDITOR
        );
{% else %}
        OpenTitleScreenDevScreenAction action = new OpenTitleScreenDevScreenAction(
                SFMTitleScreenDevScreen.DRAW_CANVAS
        );
{% endif %}

        assertTrue(action.itemIcon(CONTEXT).isEmpty());
    }
}
