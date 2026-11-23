{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.keybinding_settings %}
package ca.teamdman.sfm.client.keybinding;

import org.junit.jupiter.api.Test;
import org.lwjgl.glfw.GLFW;

import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

/** Focus/capture contract tests named after the user-facing widget surface. */
class SFMKeyBindingCaptureWidgetTests {
    @Test
    void keyboardFocusedKeycapIsRemovableWithoutMouseInput() {
        SFMKeySequenceCapture capture = new SFMKeySequenceCapture();
        capture.capture(GLFW.GLFW_KEY_EQUAL, Set.of(SFMKeyModifier.CONTROL), 100);
        capture.focusToken(0);

        assertTrue(capture.removeFocusedToken());
        assertEquals(1, capture.tokenCount());
        assertTrue(capture.removeFocusedToken());
        assertEquals(0, capture.tokenCount());
        assertTrue(capture.isEmpty());
    }
}
