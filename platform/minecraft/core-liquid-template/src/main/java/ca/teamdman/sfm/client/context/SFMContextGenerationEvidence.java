{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.context_actions or features.editor_documents or features.java_symbols or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.context;

/** Immutable contributor-local revisions captured with one projection. */
public record SFMContextGenerationEvidence(
        long contributorGeneration,
        long contentGeneration,
        long selectionGeneration,
        long relationGeneration
) {
    public static final SFMContextGenerationEvidence INITIAL =
            new SFMContextGenerationEvidence(0, 0, 0, 0);

    public SFMContextGenerationEvidence {
        requireNonNegative(contributorGeneration, "contributorGeneration");
        requireNonNegative(contentGeneration, "contentGeneration");
        requireNonNegative(selectionGeneration, "selectionGeneration");
        requireNonNegative(relationGeneration, "relationGeneration");
    }

    private static void requireNonNegative(long value, String label) {
        if (value < 0) throw new IllegalArgumentException(label + " must not be negative");
    }
}
