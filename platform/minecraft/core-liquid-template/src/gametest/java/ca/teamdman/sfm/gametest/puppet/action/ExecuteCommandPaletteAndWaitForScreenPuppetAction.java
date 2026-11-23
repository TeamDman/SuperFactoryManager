{% project_file_if features.command_palette and features.game_puppet_runtime %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.client.screen.SFMCommandPaletteScreen;
import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetHelper;

/** Executes a palette action that replaces the palette with an expected screen. */
public final class ExecuteCommandPaletteAndWaitForScreenPuppetAction implements SFMPuppetAction {
    private final String command;
    private final Class<?> expectedScreen;
    private boolean requested;
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
    private boolean inputSet;
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
{% endcase %}
    private int ticks;

    public ExecuteCommandPaletteAndWaitForScreenPuppetAction(
            String command,
            Class<?> expectedScreen
    ) {
        if (command == null || command.isBlank()) {
            throw new IllegalArgumentException("Command palette command must not be blank");
        }
        this.command = command;
        this.expectedScreen = expectedScreen;
    }

    @Override
    public String description() {
        return "execute command palette command and wait for " + expectedScreen.getSimpleName() + ": " + command;
    }

    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        if (runtime.isScreen(expectedScreen)) return true;
        if (!requested) {
            if (!runtime.isScreen(SFMCommandPaletteScreen.class)) {
                if (++ticks > SFMGamePuppetHelper.SCREEN_TIMEOUT_TICKS) {
                    throw new IllegalStateException("Timed out waiting for command palette before executing command");
                }
                return false;
            }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
            if (!inputSet) {
                inputSet = true;
                runtime.setCommandPaletteInput(command);
                return false;
            }
            if (!requested) {
                if (++ticks <= SFMGamePuppetHelper.COMMAND_PALETTE_OBSERVATION_TICKS) return false;
                requested = true;
                runtime.submitCommandPalette();
            }
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
            requested = true;
            runtime.executeCommandPalette(command);
{% endcase %}
            if (runtime.isScreen(expectedScreen)) return true;
        }
        if (++ticks > SFMGamePuppetHelper.SCREEN_TIMEOUT_TICKS) {
            throw new IllegalStateException("Timed out waiting for " + expectedScreen.getName());
        }
        return false;
    }
}
