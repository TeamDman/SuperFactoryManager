{% project_file_if features.dev_explorer_editor or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
{% project_file_if features.dev_legacy_review or targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or features.dev_legacy_review or !targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.file_explorer;

import java.util.List;

/** A safe in-memory source used by the first UI experiment. */
public final class SFMFileExplorerFixtureSource implements SFMFileExplorerSource {
    private final SFMFileExplorerSnapshot snapshot = SFMFileExplorerSnapshot.ready(List.of(
            SFMFileExplorerEntry.directory("programs", "programs", List.of(
                    SFMFileExplorerEntry.file("programs/factory.sfml", "factory.sfml"),
                    SFMFileExplorerEntry.file("programs/archive.sfmp", "archive.sfmp")
            )),
            SFMFileExplorerEntry.directory("src", "src", List.of(
                    SFMFileExplorerEntry.file("src/ReviewWorkspace.java", "ReviewWorkspace.java"),
                    SFMFileExplorerEntry.file("src/SFML.g4", "SFML.g4")
            )),
            SFMFileExplorerEntry.file("settings.json", "settings.json"),
            SFMFileExplorerEntry.file("README", "README"),
            SFMFileExplorerEntry.file("notes.unknown", "notes.unknown")
    ));

    @Override
    public String displayName() {
        return "SFM read-only fixture";
    }

    @Override
    public SFMFileExplorerSnapshot snapshot() {
        return snapshot;
    }

    @Override
    public SFMFileReadResult readText(String logicalPath) {
        return SFMFileReadResult.ready("Fixture content for " + logicalPath + "\nread-only\n");
    }
}
