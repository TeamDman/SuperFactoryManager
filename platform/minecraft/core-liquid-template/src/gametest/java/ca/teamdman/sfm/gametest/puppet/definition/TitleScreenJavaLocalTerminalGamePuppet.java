{% project_file_if features.client_actions or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.command_palette and features.game_puppet_runtime and features.terminal_focus_gestures %}
{% project_file_if features.terminal_keyboard_input or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.terminal_local and features.terminal_repl_actions %}
{% project_file_if features.workspace_panel_measurement or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.workspace_panels %}
{% project_file_if features.workspace_widget_hosts or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.workspace_focus_tracking or features.workspace_panel_actions or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
package ca.teamdman.sfm.gametest.puppet.definition;

import ca.teamdman.sfm.gametest.puppet.SFMGamePuppet;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;
import net.minecraft.ChatFormatting;
import net.minecraft.client.gui.screens.LoadingOverlay;
import net.minecraft.network.chat.Component;
import org.lwjgl.glfw.GLFW;

/** Proof of the Java-only terminal path, independent of Rust/Vox availability. */
@SFMGamePuppet
public final class TitleScreenJavaLocalTerminalGamePuppet {
    private TitleScreenJavaLocalTerminalGamePuppet() {
    }

    public static void run(SFMGamePuppetHelper puppet) {
        puppet.waitForOverlayToNotBePresent(LoadingOverlay.class);
        puppet.waitTicks(20);
        puppet.openCommandPalette();
        puppet.executeCommandPalette("sfm action invoke sfm:repl/open");
        puppet.executeTerminal("pwd");
        puppet.executeTerminal("write /workspace/hello.txt edited in game");
        puppet.executeTerminal("ls /workspace");
        puppet.executeTerminal("cat /workspace/hello.txt");
        puppet.executeTerminal("1..100");
        puppet.pressTerminalKey(GLFW.GLFW_KEY_HOME);
        puppet.capture("java-local-terminal-powershell-range", Component.literal("SFM Terminal ")
                .withStyle(ChatFormatting.GOLD)
                .append(Component.literal("Java-local PowerShell-compatible bounded range output 1..100.")));
        puppet.pressTerminalKey(GLFW.GLFW_KEY_END);
        puppet.executeTerminal("write-host -foregroundcolor cyan \"hello, world!\"");
        for (int i = 0; i < 20; i++) puppet.executeTerminal("echo scroll-row-" + i);
        puppet.scrollTerminal(6);
        puppet.executeTerminal("echo output-arrived-while-scrolled");
        puppet.pressTerminalKey(GLFW.GLFW_KEY_END);
        puppet.capture("java-local-terminal-powershell-cyan", Component.literal("SFM Terminal ")
                .withStyle(ChatFormatting.GOLD)
                .append(Component.literal("Java-local service, 1..100 output, cyan Write-Host, bounded scrollback, and explicit Rust/Vox-unavailable fallback.")));
    }
}
