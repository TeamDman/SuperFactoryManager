{% project_file_if features.dev_core %}
package ca.teamdman.sfm.client.screen.workspace;
{% if features.dev_119 %}

import java.util.Optional;
{% endif %}

@FunctionalInterface
public interface SFMWorkspacePanelHost {
    SFMWorkspacePanelHost UNAVAILABLE = (source, intent) -> SFMWorkspacePanelIntentResult.UNAVAILABLE;

    SFMWorkspacePanelIntentResult submit(SFMWorkspacePanelId source, SFMWorkspacePanelIntent intent);
{% if features.dev_119 %}

{% endif %}
{% if features.dev_119 %}
    /** Maps panel-local logical coordinates to their exact framebuffer allocation when hosted. */
    default Optional<SFMWorkspacePanelMetrics> measure(
            SFMWorkspacePanelId source,
            SFMScreenPanelBounds logicalBounds
    ) {
        return Optional.empty();
    }

{% endif %}
{% if features.dev_119 %}
    /** Resolves the exact stable panel identity without retargeting to focus. */
    default Optional<SFMScreenPanel> panel(SFMWorkspacePanelId panelId) {
        return Optional.empty();
    }
{% endif %}
}
