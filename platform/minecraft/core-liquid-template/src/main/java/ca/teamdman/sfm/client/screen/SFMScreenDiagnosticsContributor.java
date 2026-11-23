{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.screen_diagnostics %}
package ca.teamdman.sfm.client.screen;

import java.util.List;

/** Optional structured text contributed to {@code sfm:screen/diagnostics}. */
public interface SFMScreenDiagnosticsContributor {
    List<String> screenDiagnostics();
}
