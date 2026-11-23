{% project_file_if features.legacy_comment_review or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.release_review or features.review_sessions or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
package ca.teamdman.sfm.client.screen.review.comment;

import ca.teamdman.sfm.client.review.session.SFMReviewSessionV1Kernel;

import java.util.Collections;
import java.util.LinkedHashSet;
import java.util.Set;

/** UI projection of the kernel parser; comment text remains the sole hashtag authority. */
public final class SFMCommentHashtags {
    private SFMCommentHashtags() {}

    public static Set<String> derive(String text) {
        return Collections.unmodifiableSet(new LinkedHashSet<>(SFMReviewSessionV1Kernel.derivedHashtags(text)));
    }
}
