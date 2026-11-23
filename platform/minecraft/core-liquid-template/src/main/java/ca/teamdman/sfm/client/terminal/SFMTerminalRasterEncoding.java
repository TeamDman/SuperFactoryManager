{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_presentation_actions or features.terminal_remote or features.terminal_vox_runtime %}
package ca.teamdman.sfm.client.terminal;

/** Payload encodings used by the bounded terminal raster model. */
public enum SFMTerminalRasterEncoding {
    PNG,
    /**
     * Four bytes per pixel in red, green, blue, alpha order. Contract v1
     * further requires top-left origin, top-to-bottom rows, straight alpha,
     * and sRGB color values.
     */
    RGBA8
}
