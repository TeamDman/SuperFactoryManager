{% project_file_if features.dev_core %}
package ca.teamdman.sfm.client.keybinding;

public record SFMActionInvocationIntent(
        String actionId,
        String commandDraft,
        String bindingId,
        long bindingRevision,
        long firstSourceEvent,
        long lastSourceEvent
) {
}
