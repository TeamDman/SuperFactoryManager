{% project_file_if features.tunnelled_capability_invalidation %}
package ca.teamdman.sfm.common.capability;

/** Keeps position-scoped capability listeners alive with their tunnel block entity. */
public interface TunnelledBlockCapabilityRelayOwner {
    TunnelledBlockCapabilityRelay sfm$getCapabilityRelay();
}
