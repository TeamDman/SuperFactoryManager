{% project_file_if targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.release_version_4_35_0 %}
package ca.teamdman.sfm.common.capability;

/** Keeps position-scoped capability listeners alive with their tunnel block entity. */
public interface TunnelledBlockCapabilityRelayOwner {
    TunnelledBlockCapabilityRelay sfm$getCapabilityRelay();
}
