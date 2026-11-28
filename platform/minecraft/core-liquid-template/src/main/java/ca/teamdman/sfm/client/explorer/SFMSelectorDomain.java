{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.dev_119 or features.dev_explorer_editor or targets.mc_1_21_1 %}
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
