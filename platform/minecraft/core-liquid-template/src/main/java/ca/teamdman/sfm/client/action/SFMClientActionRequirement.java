{% project_file_if features.dev_core %}
package ca.teamdman.sfm.client.action;

@FunctionalInterface
public interface SFMClientActionRequirement<T> {
    SFMClientActionAvailability<T> resolve(SFMClientActionContext context);
}
