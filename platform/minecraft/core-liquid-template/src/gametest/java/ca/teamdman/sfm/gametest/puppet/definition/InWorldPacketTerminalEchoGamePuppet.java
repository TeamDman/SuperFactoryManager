{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.command_palette and features.game_puppet_runtime %}
{% project_file_if features.multiplayer_packets and features.packet_terminal_worker_tests and features.packet_transport_private %}
{% project_file_if features.packet_values and features.terminal_repl_actions and features.terminal_server_lifecycle %}
{% project_file_if features.workspace_panel_actions and features.workspace_panel_measurement and features.workspace_panels %}
{% project_file_if features.workspace_widget_hosts %}
{% project_file_if features.terminal_remote or features.terminal_vox_runtime %}
package ca.teamdman.sfm.gametest.puppet.definition;

import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;
import ca.teamdman.sfm.gametest.puppet.action.InvokePacketEchoThroughTerminalPuppetAction;
import ca.teamdman.sfm.gametest.tests.general.PacketTerminalEchoGameTest;
import net.minecraft.ChatFormatting;
import net.minecraft.network.chat.Component;

/** Visible A4.1 proof of the terminal-driven external CLI packet round trip. */
@SFMGamePuppet(timeoutTicks = 20 * 3 * 60)
public final class InWorldPacketTerminalEchoGamePuppet {
    private InWorldPacketTerminalEchoGamePuppet() {
    }

    public static void run(SFMGamePuppetHelper puppet) {
        puppet.createFreshFlatWorld();
        PacketTerminalEchoGameTest test = new PacketTerminalEchoGameTest();
        String testName = test.testName();
        puppet.startGameTest(test);
        puppet.waitForPacketObservation(PacketTerminalEchoGameTest.FIXTURE_ID);

        puppet.openCommandPalette();
        puppet.executeCommandPalette("sfm action invoke sfm:panel/open sfm:terminal");
        puppet.waitTicks(20);
        puppet.startRustTerminalThroughUi();
        puppet.waitTicks(80);

        puppet.invokePacketEchoThroughTerminal();
        puppet.waitForTerminalLine(InvokePacketEchoThroughTerminalPuppetAction.SEND_STATUS_WITNESS);
        puppet.writeTerminalContent(
                "packet-list-schema",
                InvokePacketEchoThroughTerminalPuppetAction.LIST_SCHEMA_WITNESS,
                null
        );
        puppet.writeTerminalContent(
                "packet-send-status",
                InvokePacketEchoThroughTerminalPuppetAction.SEND_STATUS_WITNESS,
                null
        );
        puppet.capture(
                "terminal-packet-echo",
                Component.literal("SFM packet circuit ")
                        .withStyle(ChatFormatting.GOLD)
                        .append(Component.literal(
                                "The in-game terminal ran the checkout-local sfm.exe and returned a packet to the world."
                        ))
        );

        puppet.closeScreenNaturally();
        puppet.waitForGameTest(testName);
        puppet.captureContainerAt(
                "terminal-packet-destination",
                PacketTerminalEchoGameTest.DESTINATION,
                Component.literal("Terminal response packet delivered to the exact loaded chest.")
                        .withStyle(ChatFormatting.GREEN)
        );
    }
}
