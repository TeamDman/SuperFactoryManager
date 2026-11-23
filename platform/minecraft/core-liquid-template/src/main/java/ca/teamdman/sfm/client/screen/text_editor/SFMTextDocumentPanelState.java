{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.editor_document_panels or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.text_editor;

import ca.teamdman.sfm.client.text_editor.SFMTextDocumentSnapshot;
import ca.teamdman.sfm.client.text_editor.SFMTextDocumentRange;

import java.util.Optional;

/** Typed safety surface used by explorer preview ownership. */
public interface SFMTextDocumentPanelState {
    boolean isReadOnly();

    Optional<SFMTextDocumentSnapshot> documentSnapshot();

    /** Moves an already-open immutable document to an exact validated range. */
    default boolean navigateToRange(SFMTextDocumentRange range) {
        return false;
    }
}
