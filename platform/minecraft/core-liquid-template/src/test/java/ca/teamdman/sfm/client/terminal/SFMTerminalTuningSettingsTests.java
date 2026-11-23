{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_properties or features.terminal_remote or features.terminal_tuning_actions or features.terminal_vox_runtime %}
package ca.teamdman.sfm.client.terminal;

import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertEquals;

class SFMTerminalTuningSettingsTests {
    @Test
    void automaticDimensionsClampToProtocolBounds() {
        assertEquals(
                new SFMTerminalTuningSettings.Effective(4096, 4096, 0, 240, 120),
                SFMTerminalTuningSettings.automatic().resolve(8192, 8192, 960, 480)
        );
    }

    @Test
    void manualDimensionsRemainExactWhenAutomaticAllocationIsLarger() {
        SFMTerminalTuningSettings manual = new SFMTerminalTuningSettings(
                2048, 1024, 32, 200, 100);

        assertEquals(
                new SFMTerminalTuningSettings.Effective(2048, 1024, 32, 200, 100),
                manual.resolve(8192, 8192, 960, 480)
        );
    }
}
