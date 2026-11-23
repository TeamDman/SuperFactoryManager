{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.canvas_text_editor or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.text_editor;

/** Half-open vertical coverage: adjacent translucent rows share one rounded boundary. */
public final class SFMTextHighlightRaster {
    private SFMTextHighlightRaster() { }

    public static int boundary(double coordinate) {
        if (!Double.isFinite(coordinate) || coordinate < Integer.MIN_VALUE || coordinate > Integer.MAX_VALUE) {
            throw new IllegalArgumentException("Highlight boundary is outside the raster domain");
        }
        return (int) Math.floor(coordinate);
    }
}
