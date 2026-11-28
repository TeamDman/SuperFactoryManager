{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.dev_core or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.text_editor;

import ca.teamdman.sfm.client.screen.SFMScreenChangeHelpers;
import ca.teamdman.sfm.client.screen.SFMTextEditorV3Screen;
import ca.teamdman.sfm.client.screen.text_editor.ISFMTextEditScreen;
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.screen.text_editor.SFMTextEditorPanel;
{% endif %}
{% if features.dev_explorer_editor %}
import ca.teamdman.sfm.client.screen.workspace.SFMScreenPanel;
{% endif %}

/** Registration for the panel-capable Text Editor v3 implementation. */
public final class SFMTextEditorV3Registration implements ISFMTextEditorRegistration {
{% if features.dev_explorer_editor %}
    @Override
    public boolean supportsReadOnlyPanel() {
        return true;
    }

{% endif %}
    @Override
    public ISFMTextEditScreen createScreen(ISFMTextEditScreenOpenContext context) {
        return new SFMTextEditorV3Screen(
                context,
                SFMScreenChangeHelpers.getCurrentScreen(),
{% if features.dev_core %}
                context.preferPush()
{% else %}
                false
{% endif %}
        );
    }

{% if features.dev_explorer_editor %}
    @Override
    public SFMScreenPanel createPanel(SFMTextEditorPanelOpenContext context) {
        return SFMTextEditorPanel.textEditorV3(context);
    }
{% endif %}
}
