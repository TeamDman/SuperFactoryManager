package ca.teamdman.sfm.client.screen.text_editor;

import ca.teamdman.sfm.client.text_editor.ISFMTextEditScreenOpenContext;
import net.minecraft.client.gui.screens.Screen;

public interface ISFMTextEditScreen {
    ISFMTextEditScreenOpenContext openContext();
    default void onPreferenceChanged() {}
{% if features.dev_explorer_editor or features.dev_119 %}
    /** Actual panel disposal, not transient screen covering or resizing. */
    default void onDocumentHostClosed() { }
{% endif %}
    default OpenBehaviour openBehaviour() {
        return OpenBehaviour.Push;
    }
    default Screen asScreen() {
        return (Screen) this;
    }

    enum OpenBehaviour {
        Push,
        Replace
    }
}
