{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.document_history or features.single_line_input or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.history;

import ca.teamdman.sfm.client.history.document.SFMDocumentHistoryContract;

import java.util.Optional;

/** Pre-dispatch raw-input sink implemented by temporal document hosts. */
public interface SFMDocumentHistoryInputTarget {
    void recordDocumentRawInput(
            long clientTick,
            SFMDocumentHistoryContract.RawEventKind kind,
            String source,
            String code,
            Optional<String> text,
            int modifiers,
            boolean consumed,
            boolean delivered
    );
}
