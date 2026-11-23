{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.client_control_cli or features.client_overlay_scenes or features.editor_documents or features.explorer_compaction or features.explorer_navigation or features.explorer_search or features.file_explorer or features.java_symbols or features.registry_explorer or features.release_review or features.review_sessions or features.route_comparison or features.selection_history or features.theme_preview_rules or features.trajectory_panels or features.workspace_counterfactuals or features.workspace_notifications or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.explorer;

/** A stable, machine-inspectable failure while parsing explorer contract text. */
public final class SFMParseException extends IllegalArgumentException {
    private final String code;
    private final int offset;

    public SFMParseException(String code, String message, int offset) {
        super(message);
        this.code = code;
        this.offset = offset;
    }

    public String code() {
        return code;
    }

    public int offset() {
        return offset;
    }
}
