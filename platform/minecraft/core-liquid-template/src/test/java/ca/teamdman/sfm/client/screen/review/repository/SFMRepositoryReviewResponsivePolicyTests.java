{% project_file_unless targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.legacy_repository_review and features.workspace_panels %}
package ca.teamdman.sfm.client.screen.review.repository;

import ca.teamdman.sfm.client.screen.workspace.SFMScreenPanelBounds;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertEquals;

class SFMRepositoryReviewResponsivePolicyTests {
    @Test
    void choosesModesFromLogicalWidthAtDocumentedBoundaries() {
        assertEquals(SFMRepositoryReviewResponsivePolicy.Mode.NARROW, mode(699));
        assertEquals(SFMRepositoryReviewResponsivePolicy.Mode.MEDIUM, mode(700));
        assertEquals(SFMRepositoryReviewResponsivePolicy.Mode.MEDIUM, mode(999));
        assertEquals(SFMRepositoryReviewResponsivePolicy.Mode.WIDE, mode(1000));
    }

    private static SFMRepositoryReviewResponsivePolicy.Mode mode(int width) {
        return SFMRepositoryReviewResponsivePolicy.mode(new SFMScreenPanelBounds(0, 0, width, 480));
    }
}
