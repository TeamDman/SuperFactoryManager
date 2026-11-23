{% project_file_if features.client_overlay_scenes or features.client_program_consent or features.file_explorer or features.registry_explorer or features.terminal_clipboard or features.terminal_properties or features.terminal_remote or features.terminal_vox_runtime or features.workspace_dividers or features.workspace_panels %}
package ca.teamdman.sfm.client.screen.workspace;

public record SFMScreenPanelBounds(int x, int y, int width, int height) {
    public SFMScreenPanelBounds inset(int pixels) {
        if (pixels < 0) throw new IllegalArgumentException("Inset must be non-negative");
        int horizontal = Math.min(width, pixels * 2);
        int vertical = Math.min(height, pixels * 2);
        return new SFMScreenPanelBounds(
                x + Math.min(pixels, width),
                y + Math.min(pixels, height),
                width - horizontal,
                height - vertical
        );
    }

    public boolean contains(double mouseX, double mouseY) {
        return mouseX >= x && mouseX < x + width && mouseY >= y && mouseY < y + height;
    }
}
