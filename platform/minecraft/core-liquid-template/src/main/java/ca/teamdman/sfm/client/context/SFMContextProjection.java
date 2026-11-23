{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.context_actions or features.editor_documents or features.java_symbols or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.context;

/** Immutable provider-neutral payload contributed by one context origin. */
public sealed interface SFMContextProjection permits
{% if features.editor_documents %}
        SFMContextDocumentProjection,
{% endif %}
        SFMContextPathProjection,
        SFMContextSpatialProjection {
}
