{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.context_actions or features.editor_documents or features.java_symbols or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.context;

import java.util.Objects;

/** One immutable origin, its payload, and the revisions that witnessed it. */
public record SFMContextContribution(
        SFMContextOriginId originId,
        SFMContextGenerationEvidence generations,
        SFMContextProjection projection
) {
    public SFMContextContribution {
        Objects.requireNonNull(originId, "originId");
        Objects.requireNonNull(generations, "generations");
        Objects.requireNonNull(projection, "projection");
    }
}
