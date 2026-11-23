{% project_file_if features.client_overlay_scenes or features.client_program_consent or features.file_explorer or features.registry_explorer or features.terminal_clipboard or features.terminal_properties or features.terminal_remote or features.terminal_vox_runtime or features.workspace_dividers or features.workspace_panels %}
package ca.teamdman.sfm.client.screen.workspace;

import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertEquals;

public class SFMScreenPanelBoundsTests {
    @Test
    public void insetReservesTheMultiplexerFrameOnEveryEdge() {
        assertEquals(
                new SFMScreenPanelBounds(11, 21, 98, 48),
                new SFMScreenPanelBounds(10, 20, 100, 50).inset(1)
        );
    }

    @Test
    public void insetClampsTinyPanelsWithoutNegativeDimensions() {
        assertEquals(
                new SFMScreenPanelBounds(1, 1, 0, 0),
                new SFMScreenPanelBounds(0, 0, 1, 1).inset(1)
        );
    }
}
