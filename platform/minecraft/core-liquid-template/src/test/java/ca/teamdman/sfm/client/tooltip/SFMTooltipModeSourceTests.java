{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.tooltip_mode_override %}
package ca.teamdman.sfm.client.tooltip;

import org.junit.jupiter.api.Test;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;

import static org.junit.jupiter.api.Assertions.*;

/** Guards physical-key compatibility and client-only wiring without depending on a native input window. */
class SFMTooltipModeSourceTests {
    @Test void deprecatedKeyQueryKeepsPhysicalSemanticsSeparateFromTooltipIntent() throws Exception {
        String utility = source("common/util/SFMItemUtils.java");
        String physical = method(utility, "isClientAndMoreInfoKeyPressed()");
        assertTrue(physical.contains("SFMEnvironmentUtils.isClient() && SFMKeyMappings.isKeyDown(SFMKeyMappings.MORE_INFO_TOOLTIP_KEY)"));
        assertFalse(physical.contains("isClientAndMoreInfoRequested"));
        assertFalse(physical.contains("SFMTooltipModeService"));
        String semantic = method(utility, "isClientAndMoreInfoRequested()");
        assertTrue(semantic.contains("SFMEnvironmentUtils.isClient() && SFMTooltipModeService.INSTANCE.isExpanded()"));
        assertFalse(semantic.contains("SFMKeyMappings.isKeyDown"));
    }

    @Test void everyInTreeMoreInfoConsumerUsesSemanticIntent() throws Exception {
{% if features.packet_values %}
        for (String item : List.of("PacketItem", "DiskItem", "LabelGunItem")) {
{% else %}
        for (String item : List.of("DiskItem", "LabelGunItem")) {
{% endif %}
            String consumer = source("common/item/" + item + ".java");
            assertTrue(consumer.contains("SFMItemUtils.isClientAndMoreInfoRequested()"), item);
            assertFalse(consumer.contains("isClientAndMoreInfoKeyPressed()"), item);
            assertFalse(consumer.contains("MORE_INFO_TOOLTIP_KEY"), item);
        }
        String form = source("client/render/FormItemRenderer.java");
        assertTrue(form.contains("SFMTooltipModeService.INSTANCE.isExpanded()"));
        assertFalse(form.contains("MORE_INFO_TOOLTIP_KEY"));
    }

    @Test void logoutWiringDistinguishesPlayerSessionsAndRegistrationStaysClientOnly() throws Exception {
        String lifecycle = source("client/tooltip/SFMTooltipModeLifecycle.java");
        assertTrue(lifecycle.contains("@SFMSubscribeEvent(SFMDist.CLIENT)"));
        assertTrue(lifecycle.contains("resetAfterLogout(SFMTooltipModeService.INSTANCE, event.getPlayer() != null)"));

        String commonRegistration = source("SFM.java");
{% case minecraft_version %}
{% when "1.19.2" %}
        int distGuard = commonRegistration.indexOf("DistExecutor.safeRunWhenOn(");
        int clientDelegate = commonRegistration.indexOf("SFMClientRegistrations::register", distGuard);
        assertTrue(distGuard >= 0 && clientDelegate > distGuard);
{% else %}
        int clientGuard = commonRegistration.indexOf("SFMEnvironmentUtils.isClient()");
        int clientDelegate = commonRegistration.indexOf("SFMClientRegistrations.register(bus)", clientGuard);
        assertTrue(clientGuard >= 0 && clientDelegate > clientGuard);
{% endcase %}
        assertFalse(commonRegistration.contains("SFMTooltipModeActions"));
        assertFalse(commonRegistration.contains("SFMMultiplayerClientRuntime"));

        String clientRegistration = source("client/SFMClientRegistrations.java");
        int clientSetup = clientRegistration.indexOf("bus.addListener((FMLClientSetupEvent event)");
{% if features.client_actions %}
        for (String contributor : List.of(
{% if features.packet_actions and features.client_program_consent and features.client_program_reads and features.touch_display_terminal_mount and features.multiplayer_packets %}
                "SFMTooltipModeActions",
                "SFMPacketActions",
                "SFMClientProgramConsentActions",
                "SFMClientProgramReadActions",
                "SFMTerminalDisplayActions"
{% else %}
                "SFMTooltipModeActions"
{% if features.packet_actions %}
{% if features.packet_transport_private or features.multiplayer_packets %}
                , "SFMPacketActions"
{% endif %}
{% endif %}
{% if features.client_program_consent %}
                , "SFMClientProgramConsentActions"
{% endif %}
{% if features.client_program_reads %}
                , "SFMClientProgramReadActions"
{% endif %}
{% if features.touch_display_terminal_mount %}
                , "SFMTerminalDisplayActions"
{% endif %}
{% endif %}
        )) {
            int action = clientRegistration.indexOf(contributor + ".register(bus)");
            assertTrue(action >= 0 && action < clientSetup, contributor);
        }
{% endif %}
{% if features.multiplayer_packets %}
        assertTrue(clientRegistration.indexOf("SFMMultiplayerClientRuntime.initialize();", clientSetup) > clientSetup);
{% endif %}
    }

    private static String method(String source, String name) {
        int start = source.indexOf("public static boolean " + name);
        assertTrue(start >= 0);
        return source.substring(start, source.indexOf("\n    }", start));
    }
    private static String source(String relative) throws Exception {
        Path current = Path.of(System.getProperty("user.dir")).toAbsolutePath().normalize();
        while (current != null) {
            for (Path project : List.of(current, current.resolve("platform/minecraft"))) {
                Path file = project.resolve("src/main/java/ca/teamdman/sfm").resolve(relative);
                if (Files.isRegularFile(file)) return Files.readString(file).replace("\r", "");
            }
            current = current.getParent();
        }
        throw new IllegalStateException("Could not locate Minecraft source: " + relative);
    }
}
