{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_119 or features.dev_core %}
package ca.teamdman.sfm.client.terminal;

/** Alpha interpretation for raw terminal raster pixels. */
public enum SFMTerminalRasterAlphaMode {
    STRAIGHT,
    /** Representable for explicit v1 rejection and possible future contracts. */
    PREMULTIPLIED
}
