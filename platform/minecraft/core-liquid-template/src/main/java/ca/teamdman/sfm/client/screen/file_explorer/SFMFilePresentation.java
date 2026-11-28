{% project_file_if features.dev_explorer_editor or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.dev_legacy_review or targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or features.dev_legacy_review or !targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.file_explorer;

import ca.teamdman.sfm.client.presentation.SFMItemIcon;

import java.util.Objects;

/** Rendering metadata. It does not affect filesystem behavior. */
public record SFMFilePresentation(
        SFMItemIcon itemIcon,
        String kindLabel,
        int textColour,
        Emphasis emphasis
) {
    public enum Emphasis {
        NORMAL,
        BOLD,
        ITALIC
    }

    public SFMFilePresentation {
        Objects.requireNonNull(itemIcon, "itemIcon");
        Objects.requireNonNull(kindLabel, "kindLabel");
        Objects.requireNonNull(emphasis, "emphasis");
    }
}
