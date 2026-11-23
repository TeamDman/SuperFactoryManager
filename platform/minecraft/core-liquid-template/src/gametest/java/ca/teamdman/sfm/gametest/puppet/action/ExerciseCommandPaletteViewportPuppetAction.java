{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.command_palette and features.game_puppet_runtime %}
package ca.teamdman.sfm.gametest.puppet.action;

import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;

/** Exercises the visible palette's real suggestion scrolling event paths. */
public record ExerciseCommandPaletteViewportPuppetAction() implements SFMPuppetAction {
    @Override
    public boolean tick(ISFMGamePuppetRuntime runtime) {
        runtime.exerciseCommandPaletteViewport();
        return true;
    }

    @Override
    public String description() {
        return "exercise command palette suggestion viewport";
    }
}
