{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.explorer_compaction %}
package ca.teamdman.sfm.client.search;

import ca.teamdman.sfm.common.localization.*;

public final class SFMExplorerCompactText {
    @SFMLocalizationDatagen public static final LocalizationEntry SET = new LocalizationEntry("gui.sfm.explorer.compact.set", "Set compact paths for this Explorer");
    @SFMLocalizationDatagen public static final LocalizationEntry ENABLE = new LocalizationEntry("gui.sfm.explorer.compact.enable", "Merge complete single-child paths in this Explorer");
    @SFMLocalizationDatagen public static final LocalizationEntry DISABLE = new LocalizationEntry("gui.sfm.explorer.compact.disable", "Disable default path merging in this Explorer");
    @SFMLocalizationDatagen public static final LocalizationEntry UNMERGE = new LocalizationEntry("gui.sfm.explorer.compact.unmerge", "Unmerge this path chain only");
    @SFMLocalizationDatagen public static final LocalizationEntry RESET = new LocalizationEntry("gui.sfm.explorer.compact.reset", "Reset compact-path overrides at and below this path");
    @SFMLocalizationDatagen public static final LocalizationEntry COPY = new LocalizationEntry("gui.sfm.explorer.compact.copy", "Copy compact-path preset as JSON");
    @SFMLocalizationDatagen public static final LocalizationEntry APPLY = new LocalizationEntry("gui.sfm.explorer.compact.apply", "Apply compact-path preset JSON to this Explorer");
    @SFMLocalizationDatagen public static final LocalizationEntry DESCRIPTION = new LocalizationEntry("gui.sfm.explorer.compact.description", "Panel-local presentation only; exact paths, selections and review contents are preserved");
    @SFMLocalizationDatagen public static final LocalizationEntry COPIED = new LocalizationEntry("gui.sfm.explorer.compact.copied", "Compact-path preset copied. Save the JSON to reuse it after restart.");
    @SFMLocalizationDatagen public static final LocalizationEntry APPLIED = new LocalizationEntry("gui.sfm.explorer.compact.applied", "Compact-path preferences applied to this Explorer");
}
