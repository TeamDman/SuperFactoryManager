{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.dev_explorer_editor or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.syntax;

import java.util.Objects;
import java.util.concurrent.CompletableFuture;

/** Client-facing query seam used by editor sessions independently of process transport. */
public interface SFMSyntaxHighlightService {
    Submission query(String originId, long originGeneration, String language, String exactSource);

    record Submission(
            SFMSyntaxHighlightRequest request,
            CompletableFuture<SFMSyntaxHighlightResult> result,
            Runnable cancellation
    ) implements AutoCloseable {
        public Submission {
            Objects.requireNonNull(request, "request");
            Objects.requireNonNull(result, "result");
            Objects.requireNonNull(cancellation, "cancellation");
        }

        public void cancel() {
            cancellation.run();
        }

        @Override
        public void close() {
            cancel();
        }
    }
}
