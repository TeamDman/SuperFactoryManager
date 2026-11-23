{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.client_control_cli or features.editor_search or features.explorer_compaction or features.explorer_navigation or features.explorer_search or features.file_explorer or features.java_symbols or features.registry_explorer or features.release_review or features.workspace_counterfactuals or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.search;

import java.util.Objects;
import java.util.concurrent.CancellationException;
import java.util.function.BooleanSupplier;

/** Owned by one synchronous search, never a timer that leaves work running after failure. */
public final class SFMMatchBudget {
    private final long maximum;
    private final BooleanSupplier cancelled;
    private long used;
    private boolean exhausted;

    public SFMMatchBudget(long maximum, BooleanSupplier cancelled) {
        if (maximum < 1) throw new IllegalArgumentException("Match budget must be positive");
        this.maximum = maximum;
        this.cancelled = Objects.requireNonNull(cancelled);
    }

    public SFMMatchBudget(long maximum) { this(maximum, () -> false); }

    public void spend(long operations) {
        if (operations < 0) throw new IllegalArgumentException("Negative match work");
        if (Thread.currentThread().isInterrupted() || cancelled.getAsBoolean())
            throw new CancellationException("Matching cancelled");
        if (exhausted || operations > maximum - used) {
            exhausted = true;
            throw new SFMTextMatcher.LimitExceeded("Matching work limit exceeded (" + maximum + " operations)");
        }
        used += operations;
    }

    public long used() { return used; }
    public boolean exhausted() { return exhausted; }
}
