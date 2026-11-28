{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_119 %}
package ca.teamdman.sfm.client.history;

import java.util.Optional;

/** Panel/content seam for resolving the explicit {@code focused} episode selector. */
public interface SFMEpisodeContext {
    Optional<String> episodeId();
}
