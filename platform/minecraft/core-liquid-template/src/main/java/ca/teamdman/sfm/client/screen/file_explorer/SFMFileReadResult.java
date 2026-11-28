{% project_file_if features.dev_explorer_editor or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.dev_legacy_review or targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or features.dev_legacy_review or !targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.file_explorer;

import java.util.Objects;

public record SFMFileReadResult(State state, String text, String message) {
    public enum State { READY, UNSUPPORTED, ERROR }

    public SFMFileReadResult {
        Objects.requireNonNull(state);
        Objects.requireNonNull(text);
        Objects.requireNonNull(message);
    }

    public static SFMFileReadResult ready(String text) {
        return new SFMFileReadResult(State.READY, text, "");
    }

    public static SFMFileReadResult unsupported(String message) {
        return new SFMFileReadResult(State.UNSUPPORTED, "", message);
    }

    public static SFMFileReadResult error(String message) {
        return new SFMFileReadResult(State.ERROR, "", message);
    }
}
