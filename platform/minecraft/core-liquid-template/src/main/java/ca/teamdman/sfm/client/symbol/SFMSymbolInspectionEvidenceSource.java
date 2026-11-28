{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_explorer_editor and features.dev_119 %}
package ca.teamdman.sfm.client.symbol;

import ca.teamdman.sfm.client.context.SFMContextDocumentProjection;

import java.util.Optional;

/** Optional focused-panel adapter for copying an already-published semantic map into a snapshot. */
public interface SFMSymbolInspectionEvidenceSource {
    Optional<SFMSymbolInspectionSnapshot.SemanticEvidence> captureSymbolInspectionEvidence(
            SFMContextDocumentProjection document,
            SFMSymbolInspectionSnapshot.CapturedPoint point
    );
}
