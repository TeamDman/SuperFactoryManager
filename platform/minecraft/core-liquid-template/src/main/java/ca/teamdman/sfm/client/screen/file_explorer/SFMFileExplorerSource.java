{% project_file_if features.dev_explorer_editor or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.dev_legacy_review or targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or features.dev_legacy_review or !targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.file_explorer;

/**
 * Supplies a bounded, read-only logical tree to the explorer.
 *
 * <p>Implementations may represent SFM workspaces, mounted disks, repository
 * sources, or explicitly accepted dropped paths. They must not grant write
 * access merely because an entry is visible.</p>
 */
public interface SFMFileExplorerSource {
    String displayName();

    SFMFileExplorerSnapshot snapshot();

    default SFMFileReadResult readText(String logicalPath) {
        return SFMFileReadResult.unsupported("This source does not expose file contents");
    }
}
