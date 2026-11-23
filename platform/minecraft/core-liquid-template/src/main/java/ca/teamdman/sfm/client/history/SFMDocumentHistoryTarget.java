{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.document_history or features.single_line_input or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.history;

/** Focused panel capability for moving a document head without destroying siblings. */
public interface SFMDocumentHistoryTarget {
    SFMHistoryGraphRuntime.OperationResult undoDocumentHistory();

    default SFMHistoryGraphRuntime.OperationResult redoDocumentHistory(String childRevisionId) {
        return SFMHistoryGraphRuntime.OperationResult.rejected(
                "This document host does not expose retained redo branches"
        );
    }
}
