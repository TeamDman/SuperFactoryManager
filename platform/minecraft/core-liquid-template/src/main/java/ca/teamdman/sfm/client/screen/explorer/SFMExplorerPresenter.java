{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.dev_core or targets.mc_1_21_1 %}
{% project_file_if features.dev_119 or features.dev_explorer_editor or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.explorer;

import ca.teamdman.sfm.client.explorer.lazy.SFMExplorerProjection;

import java.util.Optional;

/** One ordered opportunity to provide a typed presentation for an explorer row. */
@FunctionalInterface
public interface SFMExplorerPresenter {
    Optional<SFMExplorerPresentation> present(SFMExplorerProjection.Row row);
}
