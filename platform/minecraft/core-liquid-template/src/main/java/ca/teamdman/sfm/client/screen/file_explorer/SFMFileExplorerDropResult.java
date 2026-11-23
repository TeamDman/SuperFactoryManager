{% project_file_if features.file_explorer or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.legacy_file_explorer or targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or features.legacy_file_explorer or !targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.file_explorer;

import org.jetbrains.annotations.Nullable;

public record SFMFileExplorerDropResult(
        boolean accepted,
        String message,
        @Nullable SFMPathFileExplorerSource replacement
) {
    public static SFMFileExplorerDropResult accepted(SFMPathFileExplorerSource source) {
        return new SFMFileExplorerDropResult(true, "Root replaced: " + source.root().getFileName(), source);
    }

    public static SFMFileExplorerDropResult rejected(String message) {
        return new SFMFileExplorerDropResult(false, message, null);
    }
}
