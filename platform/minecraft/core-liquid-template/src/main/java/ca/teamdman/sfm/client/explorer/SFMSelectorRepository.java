{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.dev_119 or features.dev_explorer_editor or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.explorer;

/** Read-only boundary that captures one immutable selector repository view. */
@FunctionalInterface
public interface SFMSelectorRepository<I> {
    SFMSelectorRepositorySnapshot<I> snapshot();

    static <I> SFMSelectorRepository<I> immutable(SFMSelectorRepositorySnapshot<I> snapshot) {
        return () -> snapshot;
    }
}
