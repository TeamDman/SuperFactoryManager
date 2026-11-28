{% project_file_if features.dev_core %}
package ca.teamdman.sfm.client.screen.workspace;

{% if features.dev_119 %}
import org.jetbrains.annotations.Nullable;

{% endif %}
import java.util.Objects;

/** Requests a panel can make of its host without mutating Minecraft's global screen. */
public sealed interface SFMWorkspacePanelIntent {
    record Close() implements SFMWorkspacePanelIntent {
    }

{% if features.dev_explorer_editor or features.dev_119 %}
    record OpenToSide(
            SFMWorkspaceSide side,
            SFMScreenPanel panel,
{% if features.dev_explorer_editor %}
{% if features.dev_119 %}
            SFMWorkspacePanelMetadata metadata,
{% else %}
            SFMWorkspacePanelMetadata metadata
{% endif %}
{% endif %}
{% if features.dev_119 %}
            @Nullable SFMPanelReopenRecipe reopenRecipe
{% endif %}
    ) implements SFMWorkspacePanelIntent {
{% else %}
    record OpenToSide(
            SFMWorkspaceSide side,
            SFMScreenPanel panel
    ) implements SFMWorkspacePanelIntent {
{% endif %}
        public OpenToSide {
            Objects.requireNonNull(side);
            Objects.requireNonNull(panel);
{% if features.dev_explorer_editor %}
            Objects.requireNonNull(metadata);
{% endif %}
        }
{% if features.dev_explorer_editor or features.dev_119 %}

        public OpenToSide(SFMWorkspaceSide side, SFMScreenPanel panel) {
{% if features.dev_explorer_editor %}
{% if features.dev_119 %}
            this(side, panel, SFMWorkspacePanelMetadata.ordinary(), null);
{% else %}
            this(side, panel, SFMWorkspacePanelMetadata.ordinary());
{% endif %}
{% else %}
            this(side, panel, null);
{% endif %}
        }
{% endif %}
{% if features.dev_explorer_editor %}
{% if features.dev_119 %}

        public OpenToSide(
                SFMWorkspaceSide side,
                SFMScreenPanel panel,
                SFMWorkspacePanelMetadata metadata
        ) {
            this(side, panel, metadata, null);
        }
{% endif %}
{% endif %}
    }

{% if features.dev_explorer_editor or features.dev_119 %}
    record OpenAsTab(
            SFMScreenPanel panel,
{% if features.dev_explorer_editor %}
{% if features.dev_119 %}
            SFMWorkspacePanelMetadata metadata,
{% else %}
            SFMWorkspacePanelMetadata metadata
{% endif %}
{% endif %}
{% if features.dev_119 %}
            @Nullable SFMPanelReopenRecipe reopenRecipe
{% endif %}
    ) implements SFMWorkspacePanelIntent {
{% else %}
    record OpenAsTab(
            SFMScreenPanel panel
    ) implements SFMWorkspacePanelIntent {
{% endif %}
        public OpenAsTab {
            Objects.requireNonNull(panel);
{% if features.dev_explorer_editor %}
            Objects.requireNonNull(metadata);
{% endif %}
        }
{% if features.dev_explorer_editor or features.dev_119 %}

        public OpenAsTab(SFMScreenPanel panel) {
{% if features.dev_explorer_editor %}
{% if features.dev_119 %}
            this(panel, SFMWorkspacePanelMetadata.ordinary(), null);
{% else %}
            this(panel, SFMWorkspacePanelMetadata.ordinary());
{% endif %}
{% else %}
            this(panel, null);
{% endif %}
        }
{% endif %}
{% if features.dev_explorer_editor %}
{% if features.dev_119 %}

        public OpenAsTab(SFMScreenPanel panel, SFMWorkspacePanelMetadata metadata) {
            this(panel, metadata, null);
        }
{% endif %}
{% endif %}
    }
{% if features.dev_explorer_editor %}

    record Move(SFMWorkspaceSide side) implements SFMWorkspacePanelIntent {
        public Move {
            Objects.requireNonNull(side);
        }
    }

    /** Moves one existing panel entry into the pane containing another exact entry. */
    record MoveToStack(SFMWorkspacePanelId destination) implements SFMWorkspacePanelIntent {
        public MoveToStack {
            Objects.requireNonNull(destination);
        }
    }
{% endif %}
}
