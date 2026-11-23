{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_properties %}
package ca.teamdman.sfm.client.terminal;

import org.junit.jupiter.api.Test;

import java.net.InetSocketAddress;

import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

class SFMUnavailableTerminalServiceTests {
    @Test
    void javaOnlyArtifactReportsAnExplicitDisconnectedRustScene() {
        try (SFMUnavailableTerminalService service = new SFMUnavailableTerminalService(
                new InetSocketAddress("127.0.0.1", 63946))) {
            assertFalse(service.isConnected());
            assertFalse(service.isConnecting());
            assertTrue(service.failureMessage().orElseThrow()
                    .contains("Rust/Vox terminal support is not present in this artifact"));
{% if features.terminal_keyboard_input %}
            assertFalse(service.sendKey(65, 0, true, false));
{% endif %}
            assertFalse(service.resize(80, 20));
            assertFalse(service.openSession().execute("pwd").success());
        }
    }
}
