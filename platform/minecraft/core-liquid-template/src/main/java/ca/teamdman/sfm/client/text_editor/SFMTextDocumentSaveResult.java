{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.dev_explorer_editor or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.text_editor;

import net.minecraft.network.chat.Component;

import java.util.Objects;
import java.util.Optional;

/** Typed result from saving a virtual or host-backed text document. */
public record SFMTextDocumentSaveResult(
        boolean saved,
        Optional<Component> diagnostic
) {
    public SFMTextDocumentSaveResult {
        Objects.requireNonNull(diagnostic, "diagnostic");
        if (saved && diagnostic.isPresent()) {
            throw new IllegalArgumentException("A successful save cannot carry a failure diagnostic");
        }
        if (!saved && diagnostic.isEmpty()) {
            throw new IllegalArgumentException("A rejected save must explain why it was rejected");
        }
    }

    public static SFMTextDocumentSaveResult success() {
        return new SFMTextDocumentSaveResult(true, Optional.empty());
    }

    public static SFMTextDocumentSaveResult rejected(Component diagnostic) {
        return new SFMTextDocumentSaveResult(
                false,
                Optional.of(Objects.requireNonNull(diagnostic, "diagnostic"))
        );
    }
}
