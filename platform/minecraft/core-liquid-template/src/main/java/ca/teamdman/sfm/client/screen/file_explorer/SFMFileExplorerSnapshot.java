{% project_file_if features.file_explorer or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.legacy_file_explorer or targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or features.legacy_file_explorer or !targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.file_explorer;

import java.util.List;
import java.util.Objects;

public record SFMFileExplorerSnapshot(
        State state,
        List<SFMFileExplorerEntry> roots,
        String message
) {
    public enum State {
        LOADING,
        READY,
        ERROR
    }

    public SFMFileExplorerSnapshot {
        Objects.requireNonNull(state, "state");
        Objects.requireNonNull(roots, "roots");
        Objects.requireNonNull(message, "message");
        roots = List.copyOf(roots);
        if (state != State.READY && !roots.isEmpty()) {
            throw new IllegalArgumentException("Only ready snapshots may contain entries");
        }
    }

    public static SFMFileExplorerSnapshot loading(String message) {
        return new SFMFileExplorerSnapshot(State.LOADING, List.of(), message);
    }

    public static SFMFileExplorerSnapshot ready(List<SFMFileExplorerEntry> roots) {
        return new SFMFileExplorerSnapshot(State.READY, roots, "");
    }

    public static SFMFileExplorerSnapshot error(String message) {
        return new SFMFileExplorerSnapshot(State.ERROR, List.of(), message);
    }
}
