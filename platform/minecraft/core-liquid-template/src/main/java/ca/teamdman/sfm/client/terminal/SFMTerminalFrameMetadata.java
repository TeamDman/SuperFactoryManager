{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.terminal_frame_metadata %}
{% project_file_if features.terminal_properties or features.terminal_remote or features.terminal_vox_runtime or features.touch_display_terminal_mount %}
package ca.teamdman.sfm.client.terminal;

/**
 * Transport-neutral Rust frame metadata retained for presentation telemetry.
 * Durations are microseconds and are zero when the producer did not measure a
 * stage.
 */
record SFMTerminalFrameMetadata(
        long requestSequence,
        int logicalColumns,
        int logicalRows,
        /** Native payload width; raw presenters must use this dimension. */
        int panelWidth,
        /** Native payload height; raw presenters must use this dimension. */
        int panelHeight,
        /** Requested physical allocation before cell-grid remainder letterboxing. */
        int targetPanelWidth,
        /** Requested physical allocation before cell-grid remainder letterboxing. */
        int targetPanelHeight,
        int cellWidth,
        int cellHeight,
        int fontPixelSize,
        String rendererId,
        String transportId,
        long ptyDrainUs,
        long vtUpdateUs,
        long snapshotUs,
        long fontLoadUs,
        long rasterUs,
        long frameBuildUs,
        long encodeUs,
        long rustTotalUs,
        String correlationId) {
    SFMTerminalFrameMetadata {
        rendererId = rendererId == null ? "" : rendererId;
        transportId = transportId == null ? "" : transportId;
        correlationId = correlationId == null ? "" : correlationId;
    }

    /** Compatibility alias used only by the retired snapshot/frame binding. */
    String backendId() {
        return rendererId;
    }
}
