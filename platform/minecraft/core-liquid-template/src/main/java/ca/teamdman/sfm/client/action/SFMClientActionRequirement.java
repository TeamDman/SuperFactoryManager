{% project_file_if features.client_actions %}
package ca.teamdman.sfm.client.action;

@FunctionalInterface
public interface SFMClientActionRequirement<T> {
    SFMClientActionAvailability<T> resolve(SFMClientActionContext context);
}
