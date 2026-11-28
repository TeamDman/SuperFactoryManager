{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.dev_119 or features.dev_explorer_editor or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.context;

/** Immutable provider-neutral payload contributed by one context origin. */
public sealed interface SFMContextProjection permits
{% if features.dev_explorer_editor %}
        SFMContextDocumentProjection,
{% endif %}
        SFMContextPathProjection,
        SFMContextSpatialProjection {
}
