{% project_file_if features.legacy_comment_review or targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.release_review or features.review_sessions or targets.mc_1_20 or targets.mc_1_20_1 or targets.mc_1_20_2 or targets.mc_1_20_3 or targets.mc_1_20_4 or targets.mc_1_21_0 or targets.mc_1_21_1 or targets.mc_26_1_2 %}
package ca.teamdman.sfm.client.screen.review.comment;

{% if features.legacy_comment_review %}
{% else %}
import ca.teamdman.sfm.client.history.SFMCandidateHistoryContract;
import ca.teamdman.sfm.client.history.SFMHistoryGraphContract;
{% endif %}
import ca.teamdman.sfm.client.review.session.SFMReviewSessionV1;
import ca.teamdman.sfm.client.review.session.SFMReviewSessionV1Codec;
import ca.teamdman.sfm.client.review.session.SFMReviewSessionV1Kernel;
{% if features.legacy_comment_review %}
import ca.teamdman.sfm.client.review.session.SFMReviewSessionV1Store;
{% else %}
{% if features.review_sessions %}
import ca.teamdman.sfm.client.review.session.SFMReviewSessionStore;
{% endif %}
import ca.teamdman.sfm.client.review.session.SFMReviewSessionV2;
import ca.teamdman.sfm.client.review.session.SFMReviewSessionV2Codec;
{% endif %}
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
{% if features.legacy_comment_review %}
{% else %}
import java.util.Optional;
{% endif %}
import static org.junit.jupiter.api.Assertions.assertEquals;
{% if features.legacy_comment_review %}
{% else %}
import static org.junit.jupiter.api.Assertions.assertFalse;
{% endif %}
import static org.junit.jupiter.api.Assertions.assertInstanceOf;
import static org.junit.jupiter.api.Assertions.assertTrue;

class SFMReviewCommentKernelDataSourceTests {
{% if features.review_sessions or features.legacy_comment_review %}
    @Test
    void uiCommandsMutateAndPersistTheAuthoritativeKernelSession(@TempDir Path directory) throws Exception {
        SFMReviewSessionV1 fixture = SFMReviewSessionV1Codec.parse(Files.readString(fixturePath()));
{% if features.legacy_comment_review %}
        SFMReviewSessionV1Store store = new SFMReviewSessionV1Store(directory.resolve("session.json"));
        SFMReviewCommentKernelDataSource source = new SFMReviewCommentKernelDataSource(fixture, store, List.of());
{% else %}
        SFMReviewSessionStore store = new SFMReviewSessionStore(directory.resolve("session.json"));
        SFMReviewCommentKernelDataSource source = new SFMReviewCommentKernelDataSource(
                SFMReviewSessionV2Codec.migrate(fixture), store, List.of());
{% endif %}

        SFMReviewCommentDataSource.SessionView initial = source.refresh();
        assertEquals(List.of(SFMReviewCommentDataSource.Side.BEFORE, SFMReviewCommentDataSource.Side.AFTER),
                initial.documents().stream().map(SFMReviewCommentDataSource.DocumentView::side).toList());
        assertEquals(3, initial.comments().size());
        assertTrue(initial.migrations().stream().allMatch(migration ->
                migration.status() == SFMReviewCommentDataSource.EvaluationStatus.RESOLVED_EXACTLY));

        String id = source.createLiteralComment("#\"Needs Review\" Cross-side selection.", List.of(
                new SFMReviewCommentDataSource.RangeView(initial.documents().get(0).id(), 0, 5),
                new SFMReviewCommentDataSource.RangeView(initial.documents().get(1).id(), 0, 5)
        ));
{% if features.legacy_comment_review %}
        SFMReviewSessionV1.Comment created = source.session().comments().stream()
{% else %}
        SFMReviewSessionV2.Comment created = source.session().comments().stream()
{% endif %}
                .filter(comment -> comment.id().equals(id)).findFirst().orElseThrow();
{% if features.legacy_comment_review %}
        assertInstanceOf(SFMReviewSessionV1.Union.class, created.selectionRule());
{% else %}
        SFMReviewSessionV2.CommittedReviewTarget createdTarget = assertInstanceOf(
                SFMReviewSessionV2.CommittedReviewTarget.class, created.target());
        assertInstanceOf(SFMReviewSessionV1.Union.class, createdTarget.selectionRule());
{% endif %}
        assertEquals(List.of("#\"needs review\""), SFMReviewSessionV1Kernel.derivedHashtags(created.text()));

        source.editComment(id, "#approved Reviewed in game.");
        source.archiveComment(id);
{% if features.legacy_comment_review %}
{% else %}
        assertEquals(createdTarget, source.session().comments().stream()
                .filter(comment -> comment.id().equals(id)).findFirst().orElseThrow().target(),
                "ordinary comment edits and archival must retain the exact V2 target");
{% endif %}
        source.updateStyleColour("problem-underline", SFMReviewCommentDataSource.StyleChannel.BACKGROUND,
                0xFFAA11CC);

        SFMReviewCommentDataSource.CommentView archived = source.refresh().comments().stream()
                .filter(comment -> comment.id().equals(id)).findFirst().orElseThrow();
        assertTrue(archived.archived());
        assertEquals(Integer.valueOf(0xFFAA11CC), source.refresh().styleRules().stream()
                .filter(style -> style.id().equals("problem-underline")).findFirst().orElseThrow().background());
        assertEquals(source.session(), store.load().session().orElseThrow());
{% if features.legacy_comment_review %}
{% else %}
        assertTrue(Files.readString(store.path()).contains("\"schema\": \"sfm.review-session/2\""));
{% endif %}
    }
{% endif %}
{% if features.legacy_comment_review %}

{% else %}

    @Test
    void textualGutterMarkersAreNotParsedAsArgbColours() {
        SFMReviewSessionV2 empty = SFMReviewSessionV2.empty("sfm:test/text-gutter", "Text gutter marker");
        SFMReviewSessionV2 session = new SFMReviewSessionV2(
                empty.schema(),
                empty.id(),
                empty.title(),
                empty.coordinateSystem(),
                empty.revisionLanes(),
                empty.comments(),
                List.of(new SFMReviewSessionV1.StyleRule(
                        "release-change", List.of("#release-change"), 0,
                        null, null, null, "R", true
                )),
                empty.completionPolicy()
        );

        SFMReviewCommentDataSource.StyleRuleView style =
                new SFMReviewCommentKernelDataSource(session).refresh().styleRules().get(0);

        assertEquals("R", style.gutterMarker());
    }

    @Test
    void v1ConstructionMigratesConvenientlyToCommittedV2Comments() throws Exception {
        SFMReviewSessionV1 fixture = SFMReviewSessionV1Codec.parse(Files.readString(fixturePath()));

        SFMReviewCommentKernelDataSource source = new SFMReviewCommentKernelDataSource(fixture);

        assertEquals(SFMReviewSessionV2.SCHEMA, source.session().schema());
        assertTrue(source.session().comments().stream().allMatch(comment ->
                comment.target() instanceof SFMReviewSessionV2.CommittedReviewTarget));
        assertTrue(source.refresh().comments().stream().noneMatch(SFMReviewCommentDataSource.CommentView::candidate));
        assertTrue(source.refresh().comments().stream().allMatch(comment ->
                comment.targetLabel().startsWith("committed ")));
    }

    @Test
    void candidateCommentsExposeExactLabelsAndNeverProjectCommittedRanges() {
        SFMReviewSessionV2 empty = SFMReviewSessionV2.empty("sfm:test/ui-candidate", "Candidate UI");
        SFMReviewSessionV2.CandidateTrajectoryTarget target = new SFMReviewSessionV2.CandidateTrajectoryTarget(
                "sfm:test/machine",
                7,
                "plan-2",
                "route-a",
                1,
                Optional.of("step-1"),
                "state-1",
                Optional.of("state-hash"),
                SFMHistoryGraphContract.ProjectionStatus.EXTERNAL_BARRIER,
                SFMReviewSessionV2.CandidateTargetKind.ACTION,
                Optional.of("action-intent"),
                Optional.empty(),
                Optional.of("evaluator-1"),
                List.of(new SFMCandidateHistoryContract.EvaluatorEvidence("witness", "barrier"))
        );
        SFMReviewSessionV2 session = new SFMReviewSessionV2(
                empty.schema(), empty.id(), empty.title(), empty.coordinateSystem(), empty.revisionLanes(),
                List.of(new SFMReviewSessionV2.Comment(
                        "candidate-1",
                        "Inspect the future action",
                        new SFMReviewSessionV1.Provenance("human", "test", "1", List.of()),
                        target
                )),
                empty.styleRules(), empty.completionPolicy()
        );

        SFMReviewCommentDataSource.CommentView view =
                new SFMReviewCommentKernelDataSource(session).refresh().comments().get(0);

        assertTrue(view.candidate());
        assertEquals(SFMReviewCommentDataSource.EvaluationStatus.CANDIDATE_PINNED_UNAVAILABLE,
                view.evaluationStatus());
        assertTrue(view.ranges().isEmpty(), "candidate identities must not masquerade as committed ranges");
        assertEquals(
                "candidate action · machine=sfm:test/machine@7 · plan=plan-2 · route=route-a"
                        + " · position=1 · step=step-1 · action=action-intent · state=state-1"
                        + " · state-hash=state-hash · status=external_barrier",
                view.targetLabel());
        assertFalse(view.targetLabel().contains("document="));
    }

{% endif %}
    private static Path fixturePath() {
        Path cursor = Path.of("").toAbsolutePath();
        for (int depth = 0; depth < 8 && cursor != null; depth++, cursor = cursor.getParent()) {
            Path candidate = cursor.resolve("docs/architecture/fixtures/review-comment-session-v1.json");
            if (Files.isRegularFile(candidate)) return candidate;
        }
        throw new IllegalStateException("Unable to locate canonical review-comment fixture");
    }
}
