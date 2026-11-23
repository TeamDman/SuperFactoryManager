{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.keyboard_profiles or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.keybinding;

import java.util.List;

/** Matcher outcome distinguishes invocation from a still-viable reserved chord. */
public record SFMKeyBindingMatchResult(
        List<SFMActionInvocationIntent> intents,
        boolean consumed,
        List<SFMKeyBindingConflict> conflicts
) {
    public static final SFMKeyBindingMatchResult UNMATCHED =
            new SFMKeyBindingMatchResult(List.of(), false, List.of());

    public SFMKeyBindingMatchResult {
        intents = List.copyOf(intents);
        conflicts = List.copyOf(conflicts);
    }
}
