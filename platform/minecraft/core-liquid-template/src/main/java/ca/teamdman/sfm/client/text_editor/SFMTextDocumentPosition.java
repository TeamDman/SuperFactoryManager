{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.editor_documents or features.release_review or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.text_editor;

/** Zero-based Unicode-scalar line/column plus exact UTF-8 byte boundary. */
public record SFMTextDocumentPosition(int line, int column, int byteOffset) {
    public SFMTextDocumentPosition {
        if (line < 0 || column < 0 || byteOffset < 0) {
            throw new IllegalArgumentException("Text positions must not be negative");
        }
    }
}
