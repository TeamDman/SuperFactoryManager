{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.dev_core or targets.mc_1_21_1 %}
{% project_file_if features.dev_119 or features.dev_explorer_editor or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.explorer;

/**
 * Boundary between explorer presentation and the registered semantic-action
 * executor. The panel never reaches through this seam to mutate an explorer
 * session directly.
 */
@FunctionalInterface
public interface SFMExplorerSemanticActionSink {
    void submit(String canonicalCommand);
}
