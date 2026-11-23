{% project_file_unless targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.developer_tools %}
package ca.teamdman.sfm.client.action;

import ca.teamdman.sfm.client.presentation.SFMItemIcon;
import ca.teamdman.sfm.client.screen.SFMScreenChangeHelpers;
import ca.teamdman.sfm.client.screen.SFMTitleScreenDevScreen;
{% if features.legacy_file_explorer %}
import ca.teamdman.sfm.client.screen.file_explorer.SFMFilePresentationRegistry;
{% endif %}
import ca.teamdman.sfm.common.localization.LocalizationEntry;
import ca.teamdman.sfm.common.localization.SFMLocalizationDatagen;
import com.mojang.brigadier.context.CommandContext;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.network.chat.Component;

import java.util.Objects;
import java.util.Optional;

public final class OpenTitleScreenDevScreenAction implements SFMClientAction<TitleScreen> {
{% if features.legacy_file_explorer %}
    private static final SFMItemIcon FILE_EXPLORER_ICON = SFMFilePresentationRegistry
            .createDefault()
            .directoryPresentation()
            .itemIcon();

{% endif %}
    @SFMLocalizationDatagen
    public static final LocalizationEntry TEXT_EDITOR_TITLE = new LocalizationEntry(
            "gui.sfm.client_action.developer.text_editor.title",
            "Text Editor"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry TEXT_EDITOR_DESCRIPTION = new LocalizationEntry(
            "gui.sfm.client_action.developer.text_editor.description",
            "Open an empty program in the preferred SFM text editor"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry INPUT_DIAGNOSTICS_TITLE = new LocalizationEntry(
            "gui.sfm.client_action.developer.input_diagnostics.title",
            "Input Diagnostics"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry INPUT_DIAGNOSTICS_DESCRIPTION = new LocalizationEntry(
            "gui.sfm.client_action.developer.input_diagnostics.description",
            "Open the SFM input diagnostics screen"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry DRAW_CANVAS_TITLE = new LocalizationEntry(
            "gui.sfm.client_action.developer.draw_canvas.title",
            "Draw Canvas"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry DRAW_CANVAS_DESCRIPTION = new LocalizationEntry(
            "gui.sfm.client_action.developer.draw_canvas.description",
            "Open an empty SFM Draw canvas"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry FILE_EXPLORER_TITLE = new LocalizationEntry(
            "gui.sfm.client_action.developer.file_explorer.title",
            "File Explorer"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry FILE_EXPLORER_DESCRIPTION = new LocalizationEntry(
            "gui.sfm.client_action.developer.file_explorer.description",
            "Open the read-only SFM file explorer experiment"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry INSTANCE_FILE_EXPLORER_TITLE = new LocalizationEntry(
            "gui.sfm.client_action.developer.instance_file_explorer.title",
            "Instance File Explorer"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry INSTANCE_FILE_EXPLORER_DESCRIPTION = new LocalizationEntry(
            "gui.sfm.client_action.developer.instance_file_explorer.description",
            "Browse the isolated Minecraft instance read-only"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry ITEM_ICON_PICKER_TITLE = new LocalizationEntry(
            "gui.sfm.client_action.developer.item_icon_picker.title",
            "Item Icon Picker"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry ITEM_ICON_PICKER_DESCRIPTION = new LocalizationEntry(
            "gui.sfm.client_action.developer.item_icon_picker.description",
            "Search the Minecraft item registry and choose a typed icon"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry SOURCE_REVIEW_TITLE = new LocalizationEntry(
            "gui.sfm.client_action.developer.source_review.title",
            "Source Review Ledger"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry SOURCE_REVIEW_DESCRIPTION = new LocalizationEntry(
            "gui.sfm.client_action.developer.source_review.description",
            "Review fixture-driven source changes with persistent decisions and audit status"
    );
    @SFMLocalizationDatagen public static final LocalizationEntry COMMENT_REVIEW_TITLE = new LocalizationEntry(
            "gui.sfm.client_action.developer.comment_review.title", "Review Comments");
    @SFMLocalizationDatagen public static final LocalizationEntry COMMENT_REVIEW_DESCRIPTION = new LocalizationEntry(
            "gui.sfm.client_action.developer.comment_review.description", "Review before/after source with overlapping comments, derived hashtags, styles, and migration diagnostics");

    private final SFMTitleScreenDevScreen devScreen;

    public OpenTitleScreenDevScreenAction(SFMTitleScreenDevScreen devScreen) {
        this.devScreen = Objects.requireNonNull(devScreen);
    }

    @Override
    public Component title() {
        return switch (devScreen) {
            case TEXT_EDITOR -> TEXT_EDITOR_TITLE.getComponent();
{% if features.input_diagnostics_screen %}
            case INPUT_DIAG -> INPUT_DIAGNOSTICS_TITLE.getComponent();
{% endif %}
{% if features.canvas_text_editor %}
            case DRAW_CANVAS -> DRAW_CANVAS_TITLE.getComponent();
{% endif %}
{% if features.legacy_file_explorer %}
            case FILE_EXPLORER -> FILE_EXPLORER_TITLE.getComponent();
{% endif %}
{% if features.legacy_file_explorer %}
            case INSTANCE_FILE_EXPLORER -> INSTANCE_FILE_EXPLORER_TITLE.getComponent();
{% endif %}
{% if features.item_picker %}
            case ITEM_ICON_PICKER -> ITEM_ICON_PICKER_TITLE.getComponent();
{% endif %}
{% if features.legacy_source_review_ui %}
            case SOURCE_REVIEW -> SOURCE_REVIEW_TITLE.getComponent();
{% endif %}
{% if features.legacy_comment_review_ui %}
            case COMMENT_REVIEW -> COMMENT_REVIEW_TITLE.getComponent();
{% endif %}
        };
    }

    @Override
    public Component description() {
        return switch (devScreen) {
            case TEXT_EDITOR -> TEXT_EDITOR_DESCRIPTION.getComponent();
{% if features.input_diagnostics_screen %}
            case INPUT_DIAG -> INPUT_DIAGNOSTICS_DESCRIPTION.getComponent();
{% endif %}
{% if features.canvas_text_editor %}
            case DRAW_CANVAS -> DRAW_CANVAS_DESCRIPTION.getComponent();
{% endif %}
{% if features.legacy_file_explorer %}
            case FILE_EXPLORER -> FILE_EXPLORER_DESCRIPTION.getComponent();
{% endif %}
{% if features.legacy_file_explorer %}
            case INSTANCE_FILE_EXPLORER -> INSTANCE_FILE_EXPLORER_DESCRIPTION.getComponent();
{% endif %}
{% if features.item_picker %}
            case ITEM_ICON_PICKER -> ITEM_ICON_PICKER_DESCRIPTION.getComponent();
{% endif %}
{% if features.legacy_source_review_ui %}
            case SOURCE_REVIEW -> SOURCE_REVIEW_DESCRIPTION.getComponent();
{% endif %}
{% if features.legacy_comment_review_ui %}
            case COMMENT_REVIEW -> COMMENT_REVIEW_DESCRIPTION.getComponent();
{% endif %}
        };
    }

    @Override
    public Optional<SFMItemIcon> itemIcon(SFMClientActionContext context) {
{% if features.legacy_file_explorer %}
        if (devScreen == SFMTitleScreenDevScreen.FILE_EXPLORER
                || devScreen == SFMTitleScreenDevScreen.INSTANCE_FILE_EXPLORER) {
            return Optional.of(FILE_EXPLORER_ICON);
        }
{% endif %}
{% if features.item_picker %}
        if (devScreen == SFMTitleScreenDevScreen.ITEM_ICON_PICKER) {
            return Optional.of(SFMItemIcon.vanilla("compass", "Item icon picker"));
        }
{% endif %}
{% if features.legacy_source_review_ui %}
        if (devScreen == SFMTitleScreenDevScreen.SOURCE_REVIEW) {
            return Optional.of(SFMItemIcon.vanilla("writable_book", "Source review ledger"));
        }
{% endif %}
{% if features.legacy_comment_review_ui %}
        if (devScreen == SFMTitleScreenDevScreen.COMMENT_REVIEW) return Optional.of(SFMItemIcon.vanilla("writable_book", "Review comments"));
{% endif %}
        return Optional.empty();
    }

    @Override
    public SFMClientActionRequirement<TitleScreen> requirement() {
        return SFMDeveloperActionRequirement::resolve;
    }

    @Override
    public int execute(
            TitleScreen target,
            CommandContext<SFMClientActionSource> context
    ) {
        SFMScreenChangeHelpers.setScreen(devScreen.create(target));
        return 1;
    }
}
