{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.client_control_cli or features.client_overlay_scenes or features.explorer_compaction or features.explorer_navigation or features.explorer_search or features.file_explorer or features.java_symbols or features.registry_explorer or features.release_review or features.selection_history or features.workspace_counterfactuals or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.explorer;

import java.util.Optional;

/**
 * Typed boundary between a selector AST domain and one repository identity
 * type. Implementations expose data only; resolution has no UI side effects.
 */
public interface SFMSelectorDomain<I> {
    SFMEntitySelector.Domain domain();

    SFMSelectorRepository<I> repository();

    String stableText(I id);

    boolean supportsFocus();

    boolean supportsNames();

    boolean supportsResolution();

    Optional<SFMSelectorResolution.Diagnostic> unsupportedDiagnostic();
}
