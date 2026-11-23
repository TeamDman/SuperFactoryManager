{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.client_theme or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.workspace_panels or targets.mc_1_21_1 %}
{% project_file_if features.client_control_cli or features.explorer_compaction or features.explorer_navigation or features.explorer_search or features.file_explorer or features.java_symbols or features.registry_explorer or features.release_review or features.workspace_counterfactuals or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.explorer;

import ca.teamdman.sfm.client.explorer.SFMPath;
import ca.teamdman.sfm.client.explorer.lazy.SFMExplorerProjection;
import ca.teamdman.sfm.client.theme.SFMClientTheme;
import ca.teamdman.sfm.client.theme.SFMClientThemeService;

import java.util.Objects;
import java.util.Optional;
import java.util.function.Supplier;

/** Minecraft-default ItemStack presentation for filesystem-backed explorer rows. */
public final class SFMFilePathExplorerPresenter implements SFMExplorerPresenter {
    public static final String ID = "sfm:file_path";
    public static final int ORDER = 1_000;

    private final Supplier<SFMClientTheme> themeSupplier;

    public SFMFilePathExplorerPresenter() {
        this(SFMClientThemeService::active);
    }

    SFMFilePathExplorerPresenter(Supplier<SFMClientTheme> themeSupplier) {
        this.themeSupplier = Objects.requireNonNull(themeSupplier, "themeSupplier");
    }

    @Override
    public Optional<SFMExplorerPresentation> present(SFMExplorerProjection.Row row) {
        Objects.requireNonNull(row, "row");
        if (row.path().kind() != SFMPath.Kind.FILE) return Optional.empty();

        SFMClientTheme theme = Objects.requireNonNull(themeSupplier.get(), "active theme");
        String iconKey = row.entry().expandable() ? "directory" : "unknown";
        return Optional.of(new SFMExplorerPresentation(
                row.entry().label(),
                new SFMExplorerPresentation.ItemIcon(theme.fileIcon(iconKey))
        ));
    }
}
